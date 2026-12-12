#!/usr/bin/env python3
"""Collect App Store screenshots from one store-shots-apple evidence folder.

The e2e suite is the only thing that drives the app. This script copies the screenshots its
receipts name under the listing file names and normalizes every one to an opaque 8-bit RGB PNG.
"""

import argparse
import binascii
import json
import os
import struct
import sys
import tempfile
import unittest
import zlib
from pathlib import Path

IPHONE_PORTRAIT_SIZES = {(1206, 2622), (1179, 2556), (1320, 2868), (1290, 2796)}
IPAD_PORTRAIT_SIZES = {(2064, 2752), (2048, 2732)}
MAC_STORE_SIZES = {(1280, 800), (1440, 900), (2560, 1600), (2880, 1800)}

BASE_SHOTS = {
    "sign-in.png": (("store-sign-in", "shot-signin"),),
    "form-filled.png": (("store-capture", "shot-form-filled"),),
    "totals.png": (("store-capture", "shot-totals"),),
    "print-preview.png": (("store-capture", "shot-print"),),
    "home.png": (("store-capture-after-print", "shot-home"), ("store-capture", "shot-home")),
    "form-library.png": (("store-capture-after-print", "shot-library"), ("store-capture", "shot-library")),
    "profile.png": (("store-capture-after-print", "shot-profile"), ("store-capture", "shot-profile")),
    "settings.png": (("store-capture-after-print", "shot-settings"), ("store-capture", "shot-settings")),
}
LANDSCAPE_SHOT = {"home-landscape.png": (("store-capture-landscape", "shot-home-landscape"),)}
PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"


def chunk(kind, payload):
    return struct.pack(">I", len(payload)) + kind + payload + struct.pack(">I", binascii.crc32(kind + payload) & 0xffffffff)


def read_png(path):
    data = Path(path).read_bytes()
    if len(data) < 33 or data[:8] != PNG_SIGNATURE:
        raise ValueError(f"{path}: not a PNG")
    pos = 8
    ihdr = None
    compressed = []
    transparency = False
    while pos + 12 <= len(data):
        length = struct.unpack(">I", data[pos:pos + 4])[0]
        kind = data[pos + 4:pos + 8]
        end = pos + 12 + length
        if end > len(data):
            raise ValueError(f"{path}: truncated {kind.decode('latin1')} chunk")
        payload = data[pos + 8:pos + 8 + length]
        if kind == b"IHDR":
            if ihdr is not None or length != 13:
                raise ValueError(f"{path}: bad IHDR")
            ihdr = struct.unpack(">IIBBBBB", payload)
        elif kind == b"IDAT":
            compressed.append(payload)
        elif kind == b"tRNS":
            transparency = True
        elif kind == b"IEND":
            break
        pos = end
    if ihdr is None:
        raise ValueError(f"{path}: no IHDR")
    width, height, bit_depth, colour_type, compression, filtering, interlace = ihdr
    if compression != 0 or filtering != 0:
        raise ValueError(f"{path}: unsupported PNG compression or filter method")
    return {
        "width": width,
        "height": height,
        "bit_depth": bit_depth,
        "colour_type": colour_type,
        "interlace": interlace,
        "transparency": transparency,
    }, b"".join(compressed)


def png_info(path):
    info, _ = read_png(path)
    return info


def paeth(left, up, upper_left):
    estimate = left + up - upper_left
    left_distance = abs(estimate - left)
    up_distance = abs(estimate - up)
    upper_left_distance = abs(estimate - upper_left)
    if left_distance <= up_distance and left_distance <= upper_left_distance:
        return left
    if up_distance <= upper_left_distance:
        return up
    return upper_left


def unfilter_rows(path, info, compressed):
    channels = {2: 3, 6: 4}.get(info["colour_type"])
    if channels is None or info["bit_depth"] not in (8, 16):
        raise ValueError(
            f"{path}: colour type {info['colour_type']} at bit depth {info['bit_depth']} is not RGB/RGBA 8 or 16"
        )
    if info["interlace"] != 0:
        raise ValueError(f"{path}: interlaced PNGs are not supported")
    bytes_per_pixel = channels * (info["bit_depth"] // 8)
    stride = info["width"] * bytes_per_pixel
    try:
        packed = zlib.decompress(compressed)
    except zlib.error as error:
        raise ValueError(f"{path}: bad PNG image data: {error}") from None
    expected = (stride + 1) * info["height"]
    if len(packed) != expected:
        raise ValueError(f"{path}: PNG image data is {len(packed)} bytes, not {expected}")
    rows = []
    previous = bytearray(stride)
    offset = 0
    for _y in range(info["height"]):
        filter_type = packed[offset]
        offset += 1
        raw = packed[offset:offset + stride]
        offset += stride
        row = bytearray(stride)
        if filter_type == 0:
            row[:] = raw
        elif filter_type in (1, 2, 3, 4):
            for x, value in enumerate(raw):
                left = row[x - bytes_per_pixel] if x >= bytes_per_pixel else 0
                up = previous[x]
                upper_left = previous[x - bytes_per_pixel] if x >= bytes_per_pixel else 0
                if filter_type == 1:
                    add = left
                elif filter_type == 2:
                    add = up
                elif filter_type == 3:
                    add = (left + up) // 2
                else:
                    add = paeth(left, up, upper_left)
                row[x] = (value + add) & 0xff
        else:
            raise ValueError(f"{path}: unknown PNG row filter {filter_type}")
        rows.append(bytes(row))
        previous = row
    return rows


def scale16(value):
    return (value * 255 + 32767) // 65535


def pixel_rgb8(row, index, bit_depth, colour_type):
    if bit_depth == 8:
        if colour_type == 6:
            return row[index:index + 3], row[index + 3]
        return row[index:index + 3], 255
    if colour_type == 6:
        rgb = bytes(scale16((row[index + shift] << 8) | row[index + shift + 1]) for shift in (0, 2, 4))
        alpha = scale16((row[index + 6] << 8) | row[index + 7])
        return rgb, alpha
    rgb = bytes(scale16((row[index + shift] << 8) | row[index + shift + 1]) for shift in (0, 2, 4))
    return rgb, 255


def infer_background(rows, info):
    """The window's own background: the first opaque colour inward from a rounded corner."""
    bytes_per_pixel = (4 if info["colour_type"] == 6 else 3) * (info["bit_depth"] // 8)
    limit = min(64, info["width"], info["height"])
    for distance in range(limit):
        index = distance * bytes_per_pixel
        rgb, alpha = pixel_rgb8(rows[distance], index, info["bit_depth"], info["colour_type"])
        if alpha == 255:
            return tuple(rgb)
    return (255, 255, 255)


def flatten_rows(rows, info):
    background = infer_background(rows, info)
    bytes_per_pixel = (4 if info["colour_type"] == 6 else 3) * (info["bit_depth"] // 8)
    flattened = []
    for row in rows:
        out = bytearray(info["width"] * 3)
        write = 0
        for index in range(0, len(row), bytes_per_pixel):
            rgb, alpha = pixel_rgb8(row, index, info["bit_depth"], info["colour_type"])
            if alpha == 255:
                out[write:write + 3] = rgb
            else:
                for channel in range(3):
                    out[write + channel] = (rgb[channel] * alpha + background[channel] * (255 - alpha) + 127) // 255
            write += 3
        flattened.append(bytes(out))
    return flattened


def write_rgb_png(path, width, height, rows):
    payload = b"".join(b"\x00" + row for row in rows)
    data = PNG_SIGNATURE
    data += chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
    data += chunk(b"IDAT", zlib.compress(payload, 9))
    data += chunk(b"IEND", b"")
    Path(path).write_bytes(data)


def flatten_png(source, target):
    info, compressed = read_png(source)
    rows = unfilter_rows(source, info, compressed)
    flattened = flatten_rows(rows, info)
    write_rgb_png(target, info["width"], info["height"], flattened)


def receipt_path(evidence, recipe):
    matches = sorted(Path(evidence).glob(f"*-{recipe}/receipt.json"))
    if len(matches) > 1:
        raise ValueError(f"{evidence}: expected one receipt for {recipe}, found {len(matches)}")
    return matches[0] if matches else None


def screenshot_path(evidence, candidates):
    problems = []
    for recipe, step_id in candidates:
        receipt_file = receipt_path(evidence, recipe)
        if receipt_file is None:
            problems.append(f"no {recipe} receipt")
            continue
        receipt = json.loads(receipt_file.read_text(encoding="utf-8"))
        for step in receipt.get("steps", []):
            if step.get("id") == step_id:
                shot = step.get("screenshot") or {}
                path = shot.get("path") or (step.get("result") or {}).get("path")
                if path:
                    return Path(os.path.expandvars(path))
                problems.append(f"{receipt_file}: step {step_id} has no screenshot")
                break
        else:
            problems.append(f"{receipt_file}: no step {step_id}")
    raise ValueError("; ".join(problems))


def rotated(size):
    return (size[1], size[0])


def device_for_sign_in(size):
    if size in IPHONE_PORTRAIT_SIZES:
        return "iphone", size, rotated(size), True
    if size in IPAD_PORTRAIT_SIZES:
        return "ipad", size, rotated(size), True
    if size in MAC_STORE_SIZES:
        return "mac", size, None, False
    raise ValueError(
        f"sign-in capture is {size[0]}x{size[1]}, not an App Store iPhone, iPad 13-inch or Mac size"
    )


def collect(evidence, output):
    evidence = Path(evidence)
    output = Path(output)
    sign_in = screenshot_path(evidence, BASE_SHOTS["sign-in.png"])
    device, portrait, landscape, needs_landscape = device_for_sign_in(png_size(sign_in))
    shots = dict(BASE_SHOTS)
    if needs_landscape:
        shots.update(LANDSCAPE_SHOT)
    output.mkdir(parents=True, exist_ok=True)
    written = []
    for name, candidates in shots.items():
        source = screenshot_path(evidence, candidates)
        size = png_size(source)
        expected = landscape if name == "home-landscape.png" else portrait
        if size != expected:
            raise ValueError(f"{source}: {size[0]}x{size[1]}, not {expected[0]}x{expected[1]}")
        target = output / name
        flatten_png(source, target)
        written.append(target)
    return device, written


def png_size(path):
    info = png_info(path)
    return info["width"], info["height"]


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("evidence", help="the e2e --out folder")
    parser.add_argument("output", help="where the opaque App Store PNGs are written")
    args = parser.parse_args(argv)
    try:
        device, written = collect(args.evidence, args.output)
    except (OSError, ValueError, json.JSONDecodeError, zlib.error) as error:
        print(f"store-shots-apple collect: {error}", file=sys.stderr)
        return 1
    print(f"device: {device}")
    for path in written:
        print(path)
    return 0


class StoreShotsAppleCollectTests(unittest.TestCase):
    def write_rgba8(self, path, width, height, pixels):
        rows = []
        for y in range(height):
            row = b"".join(bytes(pixels[y * width + x]) for x in range(width))
            rows.append(row)
        payload = b"".join(b"\x00" + row for row in rows)
        data = PNG_SIGNATURE + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
        data += chunk(b"IDAT", zlib.compress(payload)) + chunk(b"IEND", b"")
        path.write_bytes(data)

    def write_rgba16(self, path, width, height, pixels):
        rows = []
        for y in range(height):
            row = b"".join(b"".join(struct.pack(">H", channel) for channel in pixels[y * width + x]) for x in range(width))
            rows.append(row)
        payload = b"".join(b"\x00" + row for row in rows)
        data = PNG_SIGNATURE + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 16, 6, 0, 0, 0))
        data += chunk(b"IDAT", zlib.compress(payload)) + chunk(b"IEND", b"")
        path.write_bytes(data)

    def test_flattens_rgba_on_the_window_background(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "in.png"
            target = Path(tmp) / "out.png"
            self.write_rgba8(source, 2, 2, [
                (255, 0, 0, 0), (255, 0, 0, 128),
                (0, 0, 0, 0), (200, 201, 202, 255),
            ])
            flatten_png(source, target)
            info, compressed = read_png(target)
            self.assertEqual((info["bit_depth"], info["colour_type"], info["transparency"]), (8, 2, False))
            rows = unfilter_rows(target, info, compressed)
            self.assertEqual(rows[0][:3], bytes((200, 201, 202)))
            self.assertEqual(rows[1][3:6], bytes((200, 201, 202)))

    def test_flattens_16_bit_rgba_to_8_bit_rgb(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "in16.png"
            target = Path(tmp) / "out16.png"
            self.write_rgba16(source, 1, 1, [(65535, 32768, 0, 65535)])
            flatten_png(source, target)
            info, compressed = read_png(target)
            self.assertEqual((info["bit_depth"], info["colour_type"]), (8, 2))
            rows = unfilter_rows(target, info, compressed)
            self.assertEqual(rows[0], bytes((255, 128, 0)))

    def test_infers_the_ipad_13_size_and_landscape(self):
        self.assertEqual(device_for_sign_in((2064, 2752)), ("ipad", (2064, 2752), (2752, 2064), True))
        self.assertEqual(device_for_sign_in((1206, 2622)), ("iphone", (1206, 2622), (2622, 1206), True))
        self.assertEqual(device_for_sign_in((1440, 900)), ("mac", (1440, 900), None, False))


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "test":
        sys.argv = [sys.argv[0]] + sys.argv[2:]
        unittest.main()
    raise SystemExit(main())
