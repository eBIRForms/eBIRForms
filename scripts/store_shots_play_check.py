#!/usr/bin/env python3
"""Validate the Google Play phone screenshot set from one store-shots-apple evidence folder.

Play's phone rule: every screenshot is 9:16 or 16:9, each side 320 to 3840 px,
and a listing carries 2 to 8 shots. The Android run captures at 1080x1920
(`adb shell wm size 1080x1920` before, `wm size reset` after); this check
accepts any size inside the rule rather than pinning one device.
"""

import argparse
import json
import os
import struct
import sys
import tempfile
import unittest
from pathlib import Path

MIN_SIDE = 320
MAX_SIDE = 3840
MIN_SHOTS = 2
MAX_SHOTS = 8

SHOTS = {
    "sign-in": ("store-sign-in", "shot-signin"),
    "form-filled": ("store-capture", "shot-form-filled"),
    "totals": ("store-capture", "shot-totals"),
    # no print-preview: on Android the print preview is the system print
    # page, which the runner's app-surface screenshot cannot capture
    "home": ("store-capture", "shot-home"),
    "library": ("store-capture", "shot-library"),
    "profile": ("store-capture", "shot-profile"),
    "settings": ("store-capture", "shot-settings"),
}


def png_size(path):
    header = Path(path).read_bytes()[:24]
    if len(header) < 24 or header[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path}: not a PNG")
    return struct.unpack(">II", header[16:24])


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


def play_size_error(name, size):
    width, height = size
    if not (MIN_SIDE <= width <= MAX_SIDE and MIN_SIDE <= height <= MAX_SIDE):
        return (f"{name} is {width}x{height}: a side outside {MIN_SIDE}..{MAX_SIDE} px")
    if width * 9 == height * 16 or width * 16 == height * 9:
        return None
    return f"{name} is {width}x{height}: not 9:16 or 16:9"


# Play accepts any screenshot ratio between 1:2 and 2:1 with sides of
# 320..3840 px; the tablet sets are the profile's own portrait size, so the
# check pins it exactly.
TABLET_SIZES = {
    "tablet7": (1200, 1920),
    "tablet10": (1600, 2560),
}
SETS = ("phone", "tablet7", "tablet10")


def tablet_size_error(name, size, expected):
    width, height = size
    if not (MIN_SIDE <= width <= MAX_SIDE and MIN_SIDE <= height <= MAX_SIDE):
        return (f"{name} is {width}x{height}: a side outside {MIN_SIDE}..{MAX_SIDE} px")
    if size != expected:
        return f"{name} is {width}x{height}: not the tablet profile's {expected[0]}x{expected[1]}"
    return None


def validate(evidence, shot_set="phone"):
    evidence = Path(evidence)
    if shot_set not in SETS:
        raise ValueError(f"unknown set {shot_set}: one of {', '.join(SETS)}")
    if not MIN_SHOTS <= len(SHOTS) <= MAX_SHOTS:
        raise ValueError(f"the {shot_set} set holds {len(SHOTS)} shots, outside Play's {MIN_SHOTS}..{MAX_SHOTS}")
    paths = {
        name: screenshot_path(evidence, recipe, step_id)
        for name, (recipe, step_id) in SHOTS.items()
    }
    sizes = {name: png_size(path) for name, path in paths.items()}
    for name, size in sizes.items():
        if shot_set == "phone":
            error = play_size_error(name, size)
        else:
            error = tablet_size_error(name, size, TABLET_SIZES[shot_set])
        if error:
            raise ValueError(f"{paths[name]}: {error}")
    return sizes


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("evidence", help="the e2e --out folder")
    parser.add_argument("--set", default="phone", choices=SETS, help="phone (default) or a tablet profile set")
    args = parser.parse_args(argv)
    try:
        sizes = validate(args.evidence, getattr(args, "set"))
    except (OSError, ValueError, json.JSONDecodeError) as error:
        print(f"store-shots-play check: {error}", file=sys.stderr)
        return 1
    print(f"{len(sizes)} {getattr(args, 'set')} shots inside Play's rule")
    for name, size in sizes.items():
        print(f"{name}: {size[0]}x{size[1]}")
    return 0


class StoreShotsPlayCheckTests(unittest.TestCase):
    def make_png(self, path, width, height):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b"\x89PNG\r\n\x1a\n" + b"\x00\x00\x00\x0dIHDR" + struct.pack(">II", width, height) + b"rest")

    def make_evidence(self, root, size=(1080, 1920), skip=None):
        evidence = root / "evidence"
        recipes = {}
        for name, (recipe, step_id) in SHOTS.items():
            if name == skip:
                continue
            shot = root / "shots" / f"{name}.png"
            self.make_png(shot, *size)
            recipes.setdefault(recipe, []).append({"id": step_id, "screenshot": {"path": str(shot)}})
        for index, (recipe, steps) in enumerate(recipes.items(), 1):
            folder = evidence / f"{index:02d}-{recipe}"
            folder.mkdir(parents=True, exist_ok=True)
            (folder / "receipt.json").write_text(json.dumps({"steps": steps}), encoding="utf-8")
        return evidence

    def test_accepts_a_full_1080x1920_set(self):
        with tempfile.TemporaryDirectory() as tmp:
            sizes = validate(self.make_evidence(Path(tmp)))
            self.assertEqual(len(sizes), 7)
            self.assertEqual(sizes["sign-in"], (1080, 1920))

    def test_accepts_landscape_16_9(self):
        with tempfile.TemporaryDirectory() as tmp:
            validate(self.make_evidence(Path(tmp), size=(1920, 1080)))

    def test_refuses_a_20_9_capture(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaisesRegex(ValueError, "1080x2400"):
                validate(self.make_evidence(Path(tmp), size=(1080, 2400)))

    def test_refuses_a_side_under_320(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaisesRegex(ValueError, "outside 320"):
                validate(self.make_evidence(Path(tmp), size=(180, 320)))

    def test_refuses_a_side_over_3840(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaisesRegex(ValueError, "outside 320"):
                validate(self.make_evidence(Path(tmp), size=(2160, 3841)))

    def test_refuses_a_missing_shot(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaisesRegex(ValueError, "no step"):
                validate(self.make_evidence(Path(tmp), skip="totals"))

    def test_tablet7_accepts_1200x1920(self):
        with tempfile.TemporaryDirectory() as tmp:
            sizes = validate(self.make_evidence(Path(tmp), size=(1200, 1920)), "tablet7")
            self.assertEqual(sizes["sign-in"], (1200, 1920))

    def test_tablet10_accepts_1600x2560(self):
        with tempfile.TemporaryDirectory() as tmp:
            validate(self.make_evidence(Path(tmp), size=(1600, 2560)), "tablet10")

    def test_tablet7_refuses_the_phone_size(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaisesRegex(ValueError, "1200x1920"):
                validate(self.make_evidence(Path(tmp), size=(1080, 1920)), "tablet7")

    def test_phone_still_refuses_the_tablet_size(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaisesRegex(ValueError, "not 9:16 or 16:9"):
                validate(self.make_evidence(Path(tmp), size=(1200, 1920)))

    def test_refuses_an_unknown_set(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaisesRegex(ValueError, "unknown set"):
                validate(self.make_evidence(Path(tmp)), "tablet8")

    def test_refuses_a_missing_receipt(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaisesRegex(ValueError, "expected one receipt"):
                validate(Path(tmp))


if __name__ == "__main__":
    sys.exit(main())
