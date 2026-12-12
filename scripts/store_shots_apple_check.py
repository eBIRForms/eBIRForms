#!/usr/bin/env python3
"""Validate one collected App Store screenshot folder: exact sizes, opaque 8-bit RGB PNGs."""

import argparse
import json
import struct
import sys
import tempfile
import unittest
from pathlib import Path

from store_shots_apple_collect import (
    BASE_SHOTS,
    LANDSCAPE_SHOT,
    PNG_SIGNATURE,
    chunk,
    device_for_sign_in,
    png_info,
    png_size,
)


def validate(output):
    output = Path(output)
    sign_in = output / "sign-in.png"
    if not sign_in.is_file():
        raise ValueError(f"{sign_in}: missing")
    device, portrait, landscape, needs_landscape = device_for_sign_in(png_size(sign_in))
    shots = dict(BASE_SHOTS)
    if needs_landscape:
        shots.update(LANDSCAPE_SHOT)
    sizes = {}
    for name in shots:
        path = output / name
        if not path.is_file():
            raise ValueError(f"{path}: missing")
        info = png_info(path)
        if info["bit_depth"] != 8:
            raise ValueError(f"{path}: bit depth {info['bit_depth']}, not 8")
        if info["colour_type"] != 2 or info["transparency"]:
            raise ValueError(f"{path}: not an opaque RGB PNG")
        expected = landscape if name == "home-landscape.png" else portrait
        size = (info["width"], info["height"])
        if size != expected:
            raise ValueError(f"{path}: {size[0]}x{size[1]}, not {expected[0]}x{expected[1]}")
        sizes[name] = size
    return device, sizes


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", help="the collected App Store PNG folder")
    args = parser.parse_args(argv)
    try:
        device, sizes = validate(args.output)
    except (OSError, ValueError, json.JSONDecodeError) as error:
        print(f"store-shots-apple check: {error}", file=sys.stderr)
        return 1
    print(f"device: {device}")
    for name, size in sizes.items():
        print(f"{name}: {size[0]}x{size[1]}")
    return 0


class StoreShotsAppleCheckTests(unittest.TestCase):
    def make_png(self, path, width, height, bit_depth=8, colour_type=2):
        path.parent.mkdir(parents=True, exist_ok=True)
        data = PNG_SIGNATURE + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, bit_depth, colour_type, 0, 0, 0))
        data += chunk(b"IEND", b"")
        path.write_bytes(data)

    def make_set(self, root, portrait=(1440, 900)):
        output = root / "out"
        names = dict(BASE_SHOTS)
        _device, _portrait, landscape, needs_landscape = device_for_sign_in(portrait)
        if needs_landscape:
            names.update(LANDSCAPE_SHOT)
        for name in names:
            size = landscape if name == "home-landscape.png" else portrait
            self.make_png(output / name, *size)
        return output

    def test_accepts_a_mac_set(self):
        with tempfile.TemporaryDirectory() as tmp:
            device, sizes = validate(self.make_set(Path(tmp)))
            self.assertEqual(device, "mac")
            self.assertEqual(sizes["sign-in.png"], (1440, 900))
            self.assertNotIn("home-landscape.png", sizes)

    def test_accepts_an_ipad_set_with_landscape(self):
        with tempfile.TemporaryDirectory() as tmp:
            device, sizes = validate(self.make_set(Path(tmp), (2064, 2752)))
            self.assertEqual(device, "ipad")
            self.assertEqual(sizes["home-landscape.png"], (2752, 2064))

    def test_refuses_an_alpha_channel(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = self.make_set(Path(tmp))
            self.make_png(output / "home.png", 1440, 900, colour_type=6)
            with self.assertRaisesRegex(ValueError, "not an opaque RGB PNG"):
                validate(output)

    def test_refuses_16_bit_depth(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = self.make_set(Path(tmp))
            self.make_png(output / "home.png", 1440, 900, bit_depth=16)
            with self.assertRaisesRegex(ValueError, "bit depth 16"):
                validate(output)

    def test_refuses_a_wrong_size(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = self.make_set(Path(tmp))
            self.make_png(output / "home.png", 1400, 900)
            with self.assertRaisesRegex(ValueError, "1400x900"):
                validate(output)


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "test":
        sys.argv = [sys.argv[0]] + sys.argv[2:]
        unittest.main()
    raise SystemExit(main())
