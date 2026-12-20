# -*- coding: utf-8 -*-
"""校验 .face 里的 base64 payload 能还原成原 ko（模拟 lua 的分块解码）"""
import base64, hashlib, io, re, sys

face, ko = sys.argv[1], sys.argv[2]
blob = io.open(face, "rb").read()
t = blob.decode("utf-8", "ignore")
m = re.search(r'local PAYLOAD_B64 = "([^"]*)"', t)
if not m:
    raise SystemExit("没找到 PAYLOAD_B64")
s = m.group(1)
print("payload 字符数", len(s), "==", len(s) % 8192, "余")

# 按 lua 的 8192 分块解码
out = bytearray()
i = 0
while i < len(s):
    chunk = s[i:i + 8192]
    core = chunk.rstrip("=")
    pad = (4 - len(core) % 4) % 4
    out += base64.b64decode(core + "=" * pad)
    i += 8192
raw = io.open(ko, "rb").read()
print("解出", len(out), "B / 原 ko", len(raw), "B")
print("sha256 一致:", hashlib.sha256(out).hexdigest() == hashlib.sha256(raw).hexdigest())
print("ELF:", out[:4] == b"\x7fELF")
