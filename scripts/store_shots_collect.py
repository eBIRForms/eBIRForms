#!/usr/bin/env python3
"""Collect Microsoft Store or Mac App Store screenshots from one store-shots evidence folder.

The e2e suite is the only thing that drives the app. This script only copies the screenshots
its receipts name, under the chosen store listing's file names, and refuses any shot that is
not the unscaled capture size that store's pipeline asks for.
"""

import argparse
import json
import os
import shutil
import struct
import sys
import tempfile
import unittest
from pathlib import Path

STORE_CAPTURE_WIDTH = 1600
STORE_CAPTURE_HEIGHT = 900
MAC_CAPTURE_WIDTH = 1440
MAC_CAPTURE_HEIGHT = 900


SHOTS = {
    "01-first-run.png": ("store-01-signin", "shot-start"),
    "02-main.png": ("store-02-main", "s2"),
    "03-forms.png": ("store-03-forms", "s1"),
    "04-form.png": ("store-04-form", "s1"),
    "05-form-totals.png": ("store-05-form-totals", "s9"),
    "06-validation.png": ("store-06-validation", "s2"),
    "07-print.png": ("store-07-print", "s9"),
    "08-calendar.png": ("store-08-calendar", "s2"),
    "09-profile.png": ("store-09-profile", "s4"),
    "10-main-dark.png": ("store-10-main-dark", "s9"),
}

MAC_SHOTS = {f"macos-{name}": value for name, value in SHOTS.items()}

STORES = {
    "microsoft": {"size": (STORE_CAPTURE_WIDTH, STORE_CAPTURE_HEIGHT), "shots": SHOTS},
    "mac": {"size": (MAC_CAPTURE_WIDTH, MAC_CAPTURE_HEIGHT), "shots": MAC_SHOTS},
}

# Proof stills around the Store set. The email and code pages are captured before any mock
# secret is typed; the lock still is extra evidence and never replaces one of the ten Store shots.
EXTRA_SHOTS = {
    "proof-signin-email.png": ("store-01-signin", "g2"),
    "proof-signin-code.png": ("store-01-signin", "g5"),
    "proof-lock-page.png": ("store-lock-page", "shot-lock"),
}


def png_size(path):
    header = path.read_bytes()[:24]
    if len(header) < 24 or header[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path}: not a PNG")
    return struct.unpack(">II", header[16:24])


def receipt_path(evidence, recipe):
    matches = sorted(evidence.glob(f"*-{recipe}/receipt.json"))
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
                raise ValueError(f"{receipt_file}: step {step_id} has no screenshot")
            return Path(os.path.expandvars(path))
    raise ValueError(f"{receipt_file}: no step {step_id}")


def collect(evidence, output, store="microsoft"):
    evidence = Path(evidence)
    output = Path(output)
    try:
        chosen = STORES[store]
    except KeyError:
        raise ValueError(f"unknown store {store!r}; choose one of: {', '.join(sorted(STORES))}") from None
    width, height = chosen["size"]
    output.mkdir(parents=True, exist_ok=True)
    written = []
    for name, (recipe, step_id) in (chosen["shots"] | EXTRA_SHOTS).items():
        source = screenshot_path(evidence, recipe, step_id)
        if png_size(source) != (width, height):
            size = png_size(source)
            raise ValueError(f"{source}: {size[0]}x{size[1]}, not {width}x{height}")
        target = output / name
        shutil.copyfile(source, target)
        written.append(target)
    return written


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("evidence", help="the e2e --out folder")
    parser.add_argument("output", help="where the ten Store PNGs and proof extras are written")
    parser.add_argument("--store", choices=sorted(STORES), default="microsoft")
    args = parser.parse_args(argv)
    try:
        written = collect(args.evidence, args.output, store=args.store)
    except (OSError, ValueError, json.JSONDecodeError) as error:
        print(f"store-shots collect: {error}", file=sys.stderr)
        return 1
    for path in written:
        print(path)
    return 0


class StoreShotsCollectTests(unittest.TestCase):
    def make_png(self, path, width=STORE_CAPTURE_WIDTH, height=STORE_CAPTURE_HEIGHT):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b"\x89PNG\r\n\x1a\n" + b"\x00\x00\x00\x0dIHDR" + struct.pack(">II", width, height) + b"rest")

    def make_receipt(self, evidence, index, recipe, step_id, shot):
        folder = evidence / f"{index:02d}-{recipe}"
        folder.mkdir(parents=True)
        self.make_png(shot)
        (folder / "receipt.json").write_text(json.dumps({
            "steps": [{"id": step_id, "screenshot": {"path": str(shot)}}]
        }), encoding="utf-8")

    def test_collects_the_ten_named_1600x900_shots(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            evidence = root / "evidence"
            all_shots = SHOTS | EXTRA_SHOTS
            by_recipe = {}
            for name, (recipe, step_id) in all_shots.items():
                shot = root / "shots" / f"{name}.source.png"
                self.make_png(shot)
                by_recipe.setdefault(recipe, []).append({"id": step_id, "screenshot": {"path": str(shot)}})
            for index, (recipe, steps) in enumerate(by_recipe.items(), 1):
                folder = evidence / f"{index:02d}-{recipe}"
                folder.mkdir(parents=True)
                (folder / "receipt.json").write_text(json.dumps({"steps": steps}), encoding="utf-8")
            output = root / "out"
            written = collect(evidence, output)
            self.assertEqual([path.name for path in written], list(all_shots))
            self.assertTrue(all((output / name).is_file() for name in all_shots))
            self.assertEqual(len(SHOTS), 10)
            self.assertNotIn("proof-lock-page.png", SHOTS)

    def test_store_capture_size_is_a_store_accepted_sixteen_nine_size(self):
        self.assertGreaterEqual(STORE_CAPTURE_WIDTH, 1366)
        self.assertGreaterEqual(STORE_CAPTURE_HEIGHT, 768)
        self.assertEqual(STORE_CAPTURE_WIDTH * 9, STORE_CAPTURE_HEIGHT * 16)
        recipe = json.loads((Path(__file__).resolve().parents[1] / "agent-recipes" / "e2e" / "store-00-window.json").read_text(encoding="utf-8"))
        viewport = next(step for step in recipe["steps"] if step.get("op") == "viewport")
        self.assertEqual((viewport["width"], viewport["height"]), (STORE_CAPTURE_WIDTH, STORE_CAPTURE_HEIGHT))

    def test_mac_capture_size_is_an_app_store_accepted_sixteen_ten_size(self):
        self.assertIn((MAC_CAPTURE_WIDTH, MAC_CAPTURE_HEIGHT), [(1280, 800), (1440, 900), (2560, 1600), (2880, 1800)])
        self.assertEqual(MAC_CAPTURE_WIDTH * 10, MAC_CAPTURE_HEIGHT * 16)

    def test_macos_suite_uses_the_mac_viewport_and_dark_recipe(self):
        suite = json.loads((Path(__file__).resolve().parents[1] / "agent-recipes" / "e2e" / "store-shots.json").read_text(encoding="utf-8"))
        window = next(entry for entry in suite["recipes"] if entry["name"] == "store-00-window")
        self.assertEqual(window.get("macos"), "store-00-window-mac.json")
        dark = next(entry for entry in suite["recipes"] if entry["name"] == "store-10-main-dark")
        self.assertEqual(dark.get("macos"), "store-10-main-dark.json")
        recipe = json.loads((Path(__file__).resolve().parents[1] / "agent-recipes" / "e2e" / "store-00-window-mac.json").read_text(encoding="utf-8"))
        viewport = next(step for step in recipe["steps"] if step.get("op") == "viewport")
        self.assertEqual((viewport["width"], viewport["height"]), (MAC_CAPTURE_WIDTH, MAC_CAPTURE_HEIGHT))

    def test_every_mac_store_viewport_is_the_mac_capture_size(self):
        root = Path(__file__).resolve().parents[1] / "agent-recipes" / "e2e"
        suite = json.loads((root / "store-shots.json").read_text(encoding="utf-8"))
        for name in ("store-01-setup", "store-07-print"):
            entry = next(entry for entry in suite["recipes"] if entry["name"] == name)
            self.assertEqual(entry.get("macos"), f"{name}-mac.json")
            recipe = json.loads((root / entry["macos"]).read_text(encoding="utf-8"))
            viewports = [step for step in recipe["steps"] if step.get("op") == "viewport"]
            self.assertTrue(viewports)
            for viewport in viewports:
                self.assertEqual((viewport["width"], viewport["height"]), (MAC_CAPTURE_WIDTH, MAC_CAPTURE_HEIGHT))

    def test_collects_the_ten_mac_named_1440x900_shots(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            evidence = root / "evidence"
            all_shots = MAC_SHOTS | EXTRA_SHOTS
            by_recipe = {}
            for name, (recipe, step_id) in all_shots.items():
                shot = root / "shots" / f"{name}.source.png"
                self.make_png(shot, MAC_CAPTURE_WIDTH, MAC_CAPTURE_HEIGHT)
                by_recipe.setdefault(recipe, []).append({"id": step_id, "screenshot": {"path": str(shot)}})
            for index, (recipe, steps) in enumerate(by_recipe.items(), 1):
                folder = evidence / f"{index:02d}-{recipe}"
                folder.mkdir(parents=True)
                (folder / "receipt.json").write_text(json.dumps({"steps": steps}), encoding="utf-8")
            output = root / "out"
            written = collect(evidence, output, store="mac")
            self.assertEqual([path.name for path in written], list(all_shots))
            self.assertEqual(list(MAC_SHOTS), [
                "macos-01-first-run.png",
                "macos-02-main.png",
                "macos-03-forms.png",
                "macos-04-form.png",
                "macos-05-form-totals.png",
                "macos-06-validation.png",
                "macos-07-print.png",
                "macos-08-calendar.png",
                "macos-09-profile.png",
                "macos-10-main-dark.png",
            ])
            self.assertTrue(all((output / name).is_file() for name in all_shots))

    def test_refuses_a_wrong_size(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            evidence = root / "evidence"
            recipe, step_id = SHOTS["01-first-run.png"]
            shot = root / "small.png"
            self.make_receipt(evidence, 1, recipe, step_id, shot)
            self.make_png(shot, 1604, 900)
            with self.assertRaisesRegex(ValueError, "1604x900"):
                collect(evidence, root / "out")


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "test":
        sys.argv = [sys.argv[0]] + sys.argv[2:]
        unittest.main()
    raise SystemExit(main())
