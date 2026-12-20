#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""patch_face_embed.py — 把自解包安装器原位塞进一张原生表盘容器的 lua 槽位。

为什么是"原位"：
  容器里那条 `lua/main.lua` 记录是 [u24 数据长][u8 名长][16B 0][名][数据]，
  数据长写死在记录头里，后面还跟着别的记录和一个 `0x20` 指向的块。
  改长度会让后面所有偏移错位 —— 所以把新脚本用注释补齐到**完全相同的字节数**，
  容器除这段数据区外逐字节不变。

用法:
  python scripts/patch_face_embed.py <壳.face> <模板.lua> <module.ko> <输出.face>
"""
import os
import struct
import sys

RECORD_LEN = 20


def walk(blob, start):
    """走记录链，返回 [(记录偏移, 名字, 数据起, 数据止)]。"""
    out = []
    p = start
    while p < len(blob):
        if p + RECORD_LEN > len(blob):
            return out, "越界 @%#x" % p
        data_len = blob[p] | (blob[p + 1] << 8) | (blob[p + 2] << 16)
        name_len = blob[p + 3]
        if not (4 <= name_len <= 60):
            return out, "名长异常 %d @%#x" % (name_len, p)
        if blob[p + 4:p + RECORD_LEN] != b"\0" * 16:
            return out, "保留位非零 @%#x" % p
        name = blob[p + RECORD_LEN:p + RECORD_LEN + name_len]
        if not all(32 <= c < 127 for c in name):
            return out, "名字不可打印 @%#x" % p
        d0 = p + RECORD_LEN + name_len
        d1 = d0 + data_len
        if d1 > len(blob):
            return out, "数据越界 %s" % name
        out.append((p, name, d0, d1))
        p = d1
    return out, None if p == len(blob) else "没走到文件尾 (%#x/%#x)" % (p, len(blob))


def find_chain(blob):
    for p in range(0x40, min(len(blob) - RECORD_LEN, 0x2000)):
        nl = blob[p + 3]
        if not (4 <= nl <= 60):
            continue
        if blob[p + 4:p + RECORD_LEN] != b"\0" * 16:
            continue
        name = blob[p + RECORD_LEN:p + RECORD_LEN + nl]
        if name.startswith((b"lua/", b"_lua/")) and all(32 <= c < 127 for c in name):
            return p
    raise SystemExit("扫不到记录链起点（这张不像原生表盘容器）")


def pick_lua(recs):
    lua = [(n, d0, d1) for _, n, d0, d1 in recs if n.endswith(b".lua")]
    if not lua:
        raise SystemExit("容器里没有任何 .lua 记录 —— 不是 Lua 型表盘")
    # 优先 lua/main.lua / _lua/<x>/<x>.lua，其次第一条
    for n, d0, d1 in lua:
        if n in (b"lua/main.lua",):
            return n, d0, d1, lua
    return lua[0][0], lua[0][1], lua[0][2], lua


def main(argv):
    if len(argv) != 5:
        raise SystemExit(__doc__)
    face, tpl, ko_path, out = argv[1:]
    blob = bytearray(open(face, "rb").read())
    magic, ver = struct.unpack_from("<II", blob, 0)
    if magic != 0x1234A55A:
        raise SystemExit("魔数不对: %#x" % magic)

    start = find_chain(blob)
    recs, err = walk(blob, start)
    if err:
        print("  提示: 记录链没走完（%s），但首个脚本记录已定位，继续" % err)
    name, d0, d1, all_lua = pick_lua(recs)
    slot = d1 - d0
    print("  链起点 %#x / 脚本 %s / 数据 @%#x..%#x（%d 字节）/ 版本 %#x"
          % (start, name.decode(), d0, d1, slot, ver))
    if len(all_lua) > 1:
        print("  提示: 容器里有 %d 条 .lua，用 %s"
              % (len(all_lua), name.decode()))

    import base64
    hexpay = base64.b64encode(open(ko_path, "rb").read()).decode("ascii")
    text = open(tpl, "r", encoding="utf-8").read()
    if "@PAYLOAD@" not in text:
        raise SystemExit("模板里没有 @PAYLOAD@ 占位")
    body = text.replace("@PAYLOAD@", hexpay).encode("utf-8")
    if len(body) > slot:
        raise SystemExit("模板+payload %d 字节，超过槽位 %d，塞不进去" % (len(body), slot))

    pad = slot - len(body)
    filled = body + b"\n--" + b"=" * max(0, pad - 3)
    filled = filled[:slot]
    assert len(filled) == slot, (len(filled), slot)

    blob[d0:d1] = filled
    open(out, "wb").write(bytes(blob))

    # ---- 往返校验 ----
    chk = open(out, "rb").read()
    ok = True
    ok &= len(chk) == len(open(face, "rb").read())
    ok &= chk[:d0] == bytes(open(face, "rb").read()[:d0])
    ok &= chk[d1:] == bytes(open(face, "rb").read()[d1:])
    recs2, err2 = walk(chk, start)
    got = [(n, b - a) for _, n, a, b in recs2]
    want = [(n, b - a) for _, n, a, b in recs]
    ok &= got == want
    ok &= chk[d0:d0 + 40].lstrip().startswith(b"-- Chaos")
    ok &= b"@PAYLOAD@" not in chk[d0:d1]
    print("  产物: %s (%d 字节, 与壳同尺寸)" % (out, len(chk)))
    print("  记录表不变: %s / 前缀后缀逐字节一致: %s / 槽位内容已替换: %s"
          % (got == want, chk[:d0] == bytes(open(face, "rb").read()[:d0]),
             chk[d0:d0 + 40].lstrip().startswith(b"-- Chaos")))
    import hashlib
    print("  sha256: %s" % hashlib.sha256(chk).hexdigest())
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))