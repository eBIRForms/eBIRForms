#!/usr/bin/env python3
"""Validate the iPhone/iPad Store screenshot set from one store-shots-ios evidence folder."""

import argparse
import json
import os
import struct
import sys
import tempfile
import unittest
from pathlib import Path

IPHONE_PORTRAIT_SIZES = {(1320, 2868), (1290, 2796), (1206, 2622)}
IPAD_PORTRAIT_SIZE = (2064, 2752)

SHOTS = {
    "sign-in": ("store-00-sign-in-shot", "shot01"),
    "form-library": ("store-06-library-form", "shot03"),
    "form-filled": ("store-07-fill-form", "s16"),
    "totals": ("store-08-totals", "shot05"),
    "print-preview": ("store-09-print", "shot06"),
    "home": ("store-05-home", "shot02"),
    "profile": ("store-10-profile", "shot07"),
    "settings": ("store-11-settings", "shot08"),
    "home-landscape": ("store-12-home-landscape", "shot09"),
}


def png_size(path):
    header = Path(path).read_bytes()[:24]
    if len(header) < 24 or header[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path}: not a PNG")
    return struct.unpack(">II", header[16:24])


def rotated(size):
    return (size[1], size[0])


def receipt_path(evidence, recipe):
    matches = sorted(Path(evidence).glob(f"*-{recipe}/receipt.json"))
    if len(matches) != 1:
        raise ValueError(f"{evidence}: expected one receipt for {recipe}, found {len(matches)}")
    return matches[0]


def screenshot_path(evidence, recipe, step_id):
    receipt_file = receipt_path(evidence, recipe)
    receipt = json.loads(receipt_file.read_text(encoding="utf-8"))
    for step in receipt.get("steps", []):
        if step.get("id") == step_id:
            shot = step.get("screenshot") or {}
            path = shot.get("path") or (step.get("result") or {}).get("path")
            if not path:
                raise ValueError(f"{receipt_file}: step {step_id} has no screenshot")
            return Path(os.path.expandvars(path))
    raise ValueError(f"{receipt_file}: no step {step_id}")


def expected_sizes(first_size):
    if first_size in IPHONE_PORTRAIT_SIZES:
        return "iPhone", first_size, rotated(first_size)
    if first_size == IPAD_PORTRAIT_SIZE:
        return "iPad", IPAD_PORTRAIT_SIZE, rotated(IPAD_PORTRAIT_SIZE)
    iphone = "1320x2868, 1290x2796 or 1206x2622"
    raise ValueError(
        f"sign-in capture is {first_size[0]}x{first_size[1]}, not an App Store iPhone size "
        f"({iphone}) or the 13-inch iPad size 2064x2752"
    )


def validate(evidence):
    evidence = Path(evidence)
    paths = {
        name: screenshot_path(evidence, recipe, step_id)
        for name, (recipe, step_id) in SHOTS.items()
    }
    sizes = {name: png_size(path) for name, path in paths.items()}
    device, portrait, landscape = expected_sizes(sizes["sign-in"])
    for name, size in sizes.items():
        expected = landscape if name == "home-landscape" else portrait
        if size != expected:
            raise ValueError(
                f"{paths[name]}: {name} is {size[0]}x{size[1]}, "
                f"not the {device} size {expected[0]}x{expected[1]}"
            )
    return device, sizes


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("evidence", help="the e2e --out folder")
    args = parser.parse_args(argv)
    try:
        device, sizes = validate(args.evidence)
    except (OSError, ValueError, json.JSONDecodeError) as error:
        print(f"store-shots-ios check: {error}", file=sys.stderr)
        return 1
    print(f"device: {device}")
    for name, size in sizes.items():
        print(f"{name}: {size[0]}x{size[1]}")
    return 0


class StoreShotsIosCheckTests(unittest.TestCase):
    def make_png(self, path, width, height):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b"\x89PNG\r\n\x1a\n" + b"\x00\x00\x00\x0dIHDR" + struct.pack(">II", width, height) + b"rest")

    def make_evidence(self, root, portrait=(1320, 2868)):
        evidence = root / "evidence"
        landscape = rotated(portrait)
        for index, (name, (recipe, step_id)) in enumerate(SHOTS.items(), 1):
            folder = evidence / f"{index:02d}-{recipe}"
            folder.mkdir(parents=True, exist_ok=True)
            width, height = landscape if name == "home-landscape" else portrait
            shot = root / "shots" / f"{name}.png"
            self.make_png(shot, width, height)
            (folder / "receipt.json").write_text(json.dumps({
                "steps": [{"id": step_id, "screenshot": {"path": str(shot)}}]
            }), encoding="utf-8")
        return evidence

    def test_accepts_the_iphone_69_size_and_rotated_landscape(self):
        with tempfile.TemporaryDirectory() as tmp:
            device, sizes = validate(self.make_evidence(Path(tmp)))
            self.assertEqual(device, "iPhone")
            self.assertEqual(sizes["home-landscape"], (2868, 1320))

    def test_accepts_the_ipad_13_sizes(self):
        with tempfile.TemporaryDirectory() as tmp:
            device, sizes = validate(self.make_evidence(Path(tmp), IPAD_PORTRAIT_SIZE))
            self.assertEqual(device, "iPad")
            self.assertEqual(sizes["home-landscape"], (2752, 2064))

    def test_refuses_a_wrong_size(self):
        with tempfile.TemporaryDirectory() as tmp:
            evidence = self.make_evidence(Path(tmp))
            first = evidence / "01-store-00-sign-in-shot" / "receipt.json"
            data = json.loads(first.read_text(encoding="utf-8"))
            path = Path(data["steps"][0]["screenshot"]["path"])
            self.make_png(path, 1200, 2600)
            with self.assertRaisesRegex(ValueError, "1200x2600"):
                validate(evidence)

    def test_requires_every_store_capture(self):
        with tempfile.TemporaryDirectory() as tmp:
            evidence = self.make_evidence(Path(tmp))
            receipt = evidence / "08-store-11-settings" / "receipt.json"
            data = json.loads(receipt.read_text(encoding="utf-8"))
            data["steps"] = []
            receipt.write_text(json.dumps(data), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "shot08"):
                validate(evidence)


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "test":
        sys.argv = [sys.argv[0]] + sys.argv[2:]
        unittest.main()
    raise SystemExit(main())
