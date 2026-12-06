#!/usr/bin/env python3
"""Validate the Google Play feature graphic: exactly 1024x500, PNG or JPEG."""

import argparse
import json
import struct
import sys
import tempfile
import unittest
import zlib
from pathlib import Path

WIDTH = 1024
HEIGHT = 500


def graphic_size_format(path):
    data = Path(path).read_bytes()
    if data[:8] == b"\x89PNG\r\n\x1a\n":
        width, height = struct.unpack(">II", data[16:24])
        return (width, height), "PNG"
    if data[:2] == b"\xff\xd8":
        index = 2
        while index + 9 < len(data):
            if data[index] != 0xFF:
                index += 1
                continue
            marker = data[index + 1]
            if marker in (0xC0, 0xC1, 0xC2):
                height, width = struct.unpack(">HH", data[index + 5:index + 9])
                return (width, height), "JPEG"
            length = struct.unpack(">H", data[index + 2:index + 4])[0]
            index += 2 + length
        raise ValueError(f"{path}: JPEG without a frame header")
    raise ValueError(f"{path}: not a PNG or JPEG")


def validate(path):
    size, fmt = graphic_size_format(path)
    if size != (WIDTH, HEIGHT):
        raise ValueError(f"{path} is {size[0]}x{size[1]}: the feature graphic is exactly {WIDTH}x{HEIGHT}")
    return size, fmt


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("graphic", help="the feature graphic file")
    args = parser.parse_args(argv)
    try:
        size, fmt = validate(args.graphic)
    except (OSError, ValueError) as error:
        print(f"store-play-feature check: {error}", file=sys.stderr)
        return 1
    print(f"feature graphic inside Play's rule: {size[0]}x{size[1]} {fmt}")
    return 0


def make_png(path, width, height):
    def chunk(tag, payload):
        body = tag + payload
        return struct.pack(">I", len(payload)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IEND", b""))


class FeatureCheckTests(unittest.TestCase):
    def test_accepts_a_1024x500_png(self):
        with tempfile.TemporaryDirectory() as tmp:
            png = Path(tmp) / "feature.png"
            make_png(png, 1024, 500)
            self.assertEqual(validate(png), ((1024, 500), "PNG"))

    def test_refuses_a_wrong_size(self):
        with tempfile.TemporaryDirectory() as tmp:
            png = Path(tmp) / "feature.png"
            make_png(png, 1024, 512)
            with self.assertRaisesRegex(ValueError, "1024x512"):
                validate(png)

    def test_refuses_a_non_image(self):
        with tempfile.TemporaryDirectory() as tmp:
            other = Path(tmp) / "feature.txt"
            other.write_text("no")
            with self.assertRaisesRegex(ValueError, "not a PNG or JPEG"):
                validate(other)


if __name__ == "__main__":
    sys.exit(main())
