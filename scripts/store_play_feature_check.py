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
        bit_depth, colour_type = data[24], data[25]
        transparency = False
        index = 8
        while index + 12 <= len(data):
            length = struct.unpack(">I", data[index : index + 4])[0]
            if data[index + 4 : index + 8] == b"tRNS":
                transparency = True
            if data[index + 4 : index + 8] == b"IEND":
                break
            index += 12 + length
        return (width, height), "PNG", bit_depth, colour_type, transparency
    if data[:2] == b"\xff\xd8":
        index = 2
        while index + 9 < len(data):
            if data[index] != 0xFF:
                index += 1
                continue
            marker = data[index + 1]
            if marker in (0xC0, 0xC1, 0xC2):
                height, width = struct.unpack(">HH", data[index + 5:index + 9])
                return (width, height), "JPEG", 8, 2, False
            length = struct.unpack(">H", data[index + 2:index + 4])[0]
            index += 2 + length
        raise ValueError(f"{path}: JPEG without a frame header")
    raise ValueError(f"{path}: not a PNG or JPEG")


def validate(path):
    size, fmt, bit_depth, colour_type, transparency = graphic_size_format(path)
    if size != (WIDTH, HEIGHT):
        raise ValueError(f"{path} is {size[0]}x{size[1]}: the feature graphic is exactly {WIDTH}x{HEIGHT}")
    if fmt == "PNG" and (bit_depth != 8 or colour_type != 2 or transparency):
        raise ValueError(
            f"{path}: Play takes a JPEG or a 24-bit PNG without alpha;"
            f" this one is bit depth {bit_depth}, colour type {colour_type}{' with a tRNS chunk' if transparency else ''}"
        )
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


def make_png(path, width, height, colour_type=2, transparency=False):
    def chunk(tag, payload):
        body = tag + payload
        return struct.pack(">I", len(payload)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", width, height, 8, colour_type, 0, 0, 0)
    middle = chunk(b"tRNS", b"\x00\x00\x00\x00\x00\x00") if transparency else b""
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + middle + chunk(b"IEND", b""))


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

    def test_refuses_an_rgba_png(self):
        with tempfile.TemporaryDirectory() as tmp:
            png = Path(tmp) / "feature.png"
            make_png(png, 1024, 500, colour_type=6)
            with self.assertRaisesRegex(ValueError, "colour type 6"):
                validate(png)

    def test_refuses_an_rgb_png_with_a_transparency_chunk(self):
        with tempfile.TemporaryDirectory() as tmp:
            png = Path(tmp) / "feature.png"
            make_png(png, 1024, 500, transparency=True)
            with self.assertRaisesRegex(ValueError, "tRNS"):
                validate(png)

    def test_accepts_a_1024x500_jpeg(self):
        with tempfile.TemporaryDirectory() as tmp:
            jpeg = Path(tmp) / "feature.jpg"
            frame = b"\xff\xc0" + struct.pack(">H", 17) + b"\x08" + struct.pack(">HH", 500, 1024) + b"\x03" + b"\x00" * 9
            jpeg.write_bytes(b"\xff\xd8" + frame + b"\xff\xd9")
            self.assertEqual(validate(jpeg), ((1024, 500), "JPEG"))

    def test_refuses_a_non_image(self):
        with tempfile.TemporaryDirectory() as tmp:
            other = Path(tmp) / "feature.txt"
            other.write_text("no")
            with self.assertRaisesRegex(ValueError, "not a PNG or JPEG"):
                validate(other)


if __name__ == "__main__":
    sys.exit(main())
