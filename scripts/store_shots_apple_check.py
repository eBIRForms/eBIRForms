#!/usr/bin/env python3
"""Validate the Apple Store screenshot set from one store-shots-apple evidence folder."""

import argparse
import json
import struct
import sys
import tempfile
import unittest
from pathlib import Path

ACCEPTED_MAC_STORE_SIZES = {(1280, 800), (1440, 900), (2560, 1600), (2880, 1800)}

SHOTS = {
    "sign-in": ("store-sign-in", "shot-signin"),
    "form-filled": ("store-capture", "shot-form-filled"),
    "totals": ("store-capture", "shot-totals"),
    "print-preview": ("store-capture", "shot-print"),
    "home": ("store-capture", "shot-home"),
    "form-library": ("store-capture", "shot-library"),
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
            path = shot.get("path")
            if not path:
                result = step.get("result") or {}
                path = result.get("path")
            if not path:
                raise ValueError(f"{receipt_file}: step {step_id} has no screenshot")
            return Path(path)
    raise ValueError(f"{receipt_file}: no step {step_id}")


def validate(evidence):
    evidence = Path(evidence)
    sizes = {}
    for name, (recipe, step_id) in SHOTS.items():
        source = screenshot_path(evidence, recipe, step_id)
        size = png_size(source)
        sizes[name] = size
        if size not in ACCEPTED_MAC_STORE_SIZES:
            raise ValueError(
                f"{source}: {size[0]}x{size[1]} is not a Mac App Store size "
                "(1280x800, 1440x900, 2560x1600 or 2880x1800)"
            )
    return sizes


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("evidence", help="the e2e --out folder")
    args = parser.parse_args(argv)
    try:
        sizes = validate(args.evidence)
    except (OSError, ValueError, json.JSONDecodeError) as error:
        print(f"store-shots-apple check: {error}", file=sys.stderr)
        return 1
    for name, size in sizes.items():
        print(f"{name}: {size[0]}x{size[1]}")
    return 0


class StoreShotsAppleCheckTests(unittest.TestCase):
    def make_png(self, path, width=1440, height=900):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b"\x89PNG\r\n\x1a\n" + b"\x00\x00\x00\x0dIHDR" + struct.pack(">II", width, height) + b"rest")

    def make_receipt(self, evidence, index, recipe, step_id, shot):
        folder = evidence / f"{index:02d}-{recipe}"
        folder.mkdir(parents=True, exist_ok=True)
        self.make_png(shot)
        (folder / "receipt.json").write_text(json.dumps({
            "steps": [{"id": step_id, "screenshot": {"path": str(shot)}}]
        }), encoding="utf-8")

    def make_evidence(self, root):
        evidence = root / "evidence"
        self.make_receipt(evidence, 1, "store-sign-in", "shot-signin", root / "shots" / "sign-in.png")
        capture_steps = [
            {"id": step_id, "screenshot": {"path": str(root / "shots" / f"{name}.png")}}
            for name, (recipe, step_id) in SHOTS.items() if recipe == "store-capture"
        ]
        for step in capture_steps:
            self.make_png(Path(step["screenshot"]["path"]))
        folder = evidence / "02-store-capture"
        folder.mkdir(parents=True)
        (folder / "receipt.json").write_text(json.dumps({"steps": capture_steps}), encoding="utf-8")
        return evidence

    def test_the_desktop_recipe_sizes_the_window_for_a_mac_store_capture(self):
        root = Path(__file__).resolve().parents[1]
        recipe = json.loads((root / "agent-recipes" / "e2e" / "store-sign-in-mock-desktop.json").read_text(encoding="utf-8"))
        viewport = next(step for step in recipe["steps"] if step.get("op") == "viewport")
        self.assertEqual((viewport["width"], viewport["height"]), (1440, 900))
        capture = json.loads((root / "agent-recipes" / "e2e" / "store-capture-desktop.json").read_text(encoding="utf-8"))
        self.assertIn("shot-print", [step.get("id") for step in capture["steps"]])

    def test_accepts_each_mac_store_size(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            evidence = self.make_evidence(root)
            for size in sorted(ACCEPTED_MAC_STORE_SIZES):
                shot = root / "shots" / "sign-in.png"
                self.make_png(shot, *size)
                with self.subTest(size=size):
                    self.assertEqual(validate(evidence)["sign-in"], size)

    def test_refuses_a_capture_that_is_not_a_mac_store_size(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            evidence = self.make_evidence(root)
            self.make_png(root / "shots" / "sign-in.png", 1200, 800)
            with self.assertRaisesRegex(ValueError, "1200x800"):
                validate(evidence)

    def test_requires_the_print_preview_capture(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            evidence = self.make_evidence(root)
            receipt = evidence / "02-store-capture" / "receipt.json"
            data = json.loads(receipt.read_text(encoding="utf-8"))
            data["steps"] = [step for step in data["steps"] if step["id"] != "shot-print"]
            receipt.write_text(json.dumps(data), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "shot-print"):
                validate(evidence)


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "test":
        sys.argv = [sys.argv[0]] + sys.argv[2:]
        unittest.main()
    raise SystemExit(main())
