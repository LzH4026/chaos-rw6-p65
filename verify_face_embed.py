#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""自检：把打好的 .face 里那段脚本挖出来，验证内嵌 payload 能还原成一模一样的 ko。

用法: python scripts\\verify_face_embed.py <face> <ko>
"""
import hashlib
import re
import sys


def main(face, ko_path):
    d = open(face, "rb").read()
    d0, d1 = 0x160, 0x1E2BE
    slot = d[d0:d1]
    print("槽位长度 %d（应为 123230）" % len(slot))
    print("开头: %r" % slot[:38])
    print("结尾: %r" % slot[-38:])
    m = re.search(rb'local PAYLOAD_HEX = "([0-9a-f]+)"', slot)
    if not m:
        print("找不到 PAYLOAD_HEX")
        return 1
    hexs = m.group(1)
    print("hex 长度 %d（应为 88136）" % len(hexs))
    got = bytes.fromhex(hexs.decode())
    ko = open(ko_path, "rb").read()
    h1, h2 = hashlib.sha256(got), hashlib.sha256(ko)
    print("解出 %d B  sha256 %s" % (len(got), h1.hexdigest()[:16]))
    print("原ko %d B  sha256 %s" % (len(ko), h2.hexdigest()[:16]))
    print("一致: %s" % (h1.digest() == h2.digest()))
    print("ELF 头: %r" % got[:4])
    print("残留占位符: %s" % (b"@PAYLOAD@" in slot))
    return 0 if h1.digest() == h2.digest() else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1], sys.argv[2]))