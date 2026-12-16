#!/usr/bin/env python3
"""Nhúng assets/logos/*.svg vào src/ui.html (giữa 2 dấu /*ICONS_START*/ và /*ICONS_END*/)."""
import base64, glob, os, re
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
icons = {}
for f in sorted(glob.glob(os.path.join(root, "assets/logos/*.svg"))):
    data = open(f, "rb").read()
    icons[os.path.basename(f)[:-4]] = "data:image/svg+xml;base64," + base64.b64encode(data).decode()
block = "/*ICONS_START*/const ICONS={" + ",".join(f'"{k}":"{v}"' for k, v in icons.items()) + "};/*ICONS_END*/"
p = os.path.join(root, "src/ui.html")
s = open(p, encoding="utf-8").read()
s = re.sub(r"/\*ICONS_START\*/.*?/\*ICONS_END\*/", lambda m: block, s, flags=re.S)
open(p, "w", encoding="utf-8").write(s)
print("embedded", len(icons), "icons,", len(block) // 1024, "KB")
