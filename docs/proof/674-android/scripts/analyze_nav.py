#!/usr/bin/env python3
"""Summarize the bottom navigation-strip colors in one proof screenshot."""
import sys
from PIL import Image

path = sys.argv[1]
im = Image.open(path).convert("RGB")
w, h = im.size
# API 35's 3-button strip on the proof emulator is the bottom 126 physical px.
# Sample the horizontal middle away from the buttons themselves.
x = w // 2
rows = [h - 12, h - 40, h - 80, h - 127, h - 130, h - 160]
for y in rows:
    print(f"y={y} rgb={im.getpixel((x, y))}")
strip = im.getpixel((x, h - 40))
above = im.getpixel((x, h - 160))
delta = sum(abs(a - b) for a, b in zip(strip, above))
print(f"strip={strip} above={above} delta={delta}")
