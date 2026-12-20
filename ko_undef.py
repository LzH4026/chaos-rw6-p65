#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""ko_undef.py — 列 Vela modlib .ko 的未定义符号（装不进去的第一嫌疑）。

modlib 装载时按名字从固件符号表解析未定义符号；解析不到就是
`insmod failed: 2`。所以出包前先看这份清单里有没有不该出现的东西。

用法: python ko_undef.py <module.ko>
"""
import struct
import sys


def main(path):
    d = open(path, "rb").read()
    e_shoff, = struct.unpack_from("<I", d, 0x20)
    e_shentsize, e_shnum, _ = struct.unpack_from("<HHH", d, 0x2E)
    undef = []
    defined = 0
    for i in range(e_shnum):
        h = e_shoff + i * e_shentsize
        (sh_name, sh_type, sh_flags, sh_addr, sh_offset,
         sh_size, sh_link, sh_info, sh_align, sh_entsize) = struct.unpack_from("<10I", d, h)
        if sh_type != 2:  # SHT_SYMTAB
            continue
        str_off = struct.unpack_from("<I", d, e_shoff + sh_link * e_shentsize + 16)[0]
        entsize = sh_entsize or 16
        for k in range(sh_size // entsize):
            so = sh_offset + k * entsize
            st_name, st_value, st_size, st_info, st_other, st_shndx = struct.unpack_from(
                "<IIIBBH", d, so)
            if st_name == 0:
                continue
            end = d.index(b"\x00", str_off + st_name)
            nb = d[str_off + st_name:end]
            try:
                nm = nb.decode("ascii")
            except UnicodeDecodeError:
                nm = nb.decode("utf-8", "replace")
            if st_shndx == 0:
                undef.append((nm, st_info))
            else:
                defined += 1
    # ARM 映射符号 $t/$d/$a 是本地标记，不是真正的未定义引用
    names = sorted({nm for nm, _ in undef if not nm.startswith("$")})
    print("已定义符号: %d" % defined)
    print("未定义符号: %d" % len(names))
    for nm in names[:400]:
        print("  U %s" % nm)
    if names:
        print("!! 有真实未定义符号，装载会失败")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))