#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""ko_entry_patch.py — 给 Vela / NuttX modlib 的 .ko 补 ELF 头 `e_entry`。

为什么必须有这一步（.qoder/skills/p65-anchor-exec-probe 的原话）:
  p65 的 modlib 拿 **ELF 头 `e_entry`** 当模块入口；`rust-lld -r` 的部分链接产物
  e_entry 恒为 0 ⇒ insmod 一跳死在 0，表现是 guest 卡死（串口只留一行命令回显、
  NSH 与 monitor 全 503），不是报错。

补丁口径:
  e_entry = `module_main` 的 `st_value`（节内偏移，Thumb 位已由链接器置 1）。
  不要自己 `|1`，也不要加 sh_addr —— 加载器按节搬完再跳这个值。

用法:
  python ko_entry_patch.py <module.ko> [--symbol module_main] [--out out.ko] [--check]

  --check  只读：打印当前 e_entry 与目标符号，不改文件（用于出包后的自检）。
"""
import struct
import sys

ELF_HDR_ENTRY_OFF = 0x18
SHT_SYMTAB = 2
ELF32_SYM_SIZE = 16


def _cstr(buf, off):
    end = buf.index(b"\x00", off)
    return bytes(buf[off:end]).decode("utf-8", "replace")


def find_symbol(buf, want):
    """在 ELF32 ET_REL 里按名字取 (st_value, st_shndx, st_info)。"""
    if bytes(buf[:4]) != b"\x7fELF":
        raise SystemExit("不是 ELF 文件")
    if buf[4] != 1:
        raise SystemExit("不是 ELF32（e_ident[EI_CLASS] != 1）")
    e_shoff, = struct.unpack_from("<I", buf, 0x20)
    e_shentsize, e_shnum, e_shstrndx = struct.unpack_from("<HHH", buf, 0x2E)
    if e_shoff == 0 or e_shnum == 0:
        raise SystemExit("没有节头表，无法定位符号")

    for i in range(e_shnum):
        h = e_shoff + i * e_shentsize
        (sh_name, sh_type, sh_flags, sh_addr, sh_offset,
         sh_size, sh_link, sh_info, sh_addralign, sh_entsize) = struct.unpack_from("<10I", buf, h)
        if sh_type != SHT_SYMTAB:
            continue
        sym_off, sym_size = sh_offset, sh_size
        str_off = struct.unpack_from("<I", buf, e_shoff + sh_link * e_shentsize + 16)[0]
        entsize = sh_entsize or ELF32_SYM_SIZE
        for k in range(sym_size // entsize):
            so = sym_off + k * entsize
            st_name, st_value, st_size, st_info, st_other, st_shndx = struct.unpack_from(
                "<IIIBBH", buf, so)
            if st_name == 0:
                continue
            if _cstr(buf, str_off + st_name) == want:
                return st_value, st_shndx, st_info
    return None


def main(argv):
    if len(argv) < 2:
        raise SystemExit(__doc__)
    path = argv[1]
    symbol = "module_main"
    out = None
    check = False
    args = argv[2:]
    i = 0
    while i < len(args):
        if args[i] == "--symbol" and i + 1 < len(args):
            symbol = args[i + 1]
            i += 2
        elif args[i] == "--out" and i + 1 < len(args):
            out = args[i + 1]
            i += 2
        elif args[i] == "--check":
            check = True
            i += 1
        else:
            raise SystemExit("未知参数: %s" % args[i])

    buf = bytearray(open(path, "rb").read())
    cur, = struct.unpack_from("<I", buf, ELF_HDR_ENTRY_OFF)
    hit = find_symbol(buf, symbol)
    if hit is None:
        raise SystemExit("符号 %s 不在 %s 的符号表里（-u 没保住？）" % (symbol, path))
    st_value, st_shndx, st_info = hit
    if st_shndx == 0:
        raise SystemExit("符号 %s 是未定义（SHN_UNDEF），不能当模块入口" % symbol)

    if check:
        ok = cur == st_value
        print("%s: e_entry=0x%08X  %s=0x%08X (shndx=%d)  -> %s"
              % (path, cur, symbol, st_value, st_shndx, "OK" if ok else "未补"))
        return 0 if ok else 1

    if cur != st_value:
        struct.pack_into("<I", buf, ELF_HDR_ENTRY_OFF, st_value)
    dst = out or path
    open(dst, "wb").write(bytes(buf))
    print("%s: e_entry 0x%08X -> 0x%08X (%s, shndx=%d)"
          % (dst, cur, st_value, symbol, st_shndx))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))