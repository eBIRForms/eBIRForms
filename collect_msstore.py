"""Collect the six 1600x900 Microsoft Store screenshots from an msstore-shots evidence folder."""
import argparse
import hashlib
import json
import os
import shutil
import sys
from pathlib import Path

SHOTS = {
    "01-first-run.png": ("store-01-signin", "shot-start"),
    "02-home.png": ("store-02-main", "s2"),
    "03-form-library.png": ("store-03-forms", "s1"),
    "04-filled-form-2551q.png": ("msstore-04-filled-form", "shot-filled"),
    "05-print-preview.png": ("store-07-print", "s9"),
    "06-tin-verification.png": ("msstore-06-verify", "shot-verify"),
}
SIZE = (1600, 900)

def png_size(path):
    data = Path(path).read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path}: not a PNG")
    return int.from_bytes(data[16:20], "big"), int.from_bytes(data[20:24], "big")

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
            if path:
                return Path(os.path.expandvars(path))
            raise ValueError(f"{receipt_file}: step {step_id} has no screenshot")
    raise ValueError(f"{receipt_file}: no step {step_id}")

def collect(evidence, output):
    output = Path(output)
    output.mkdir(parents=True, exist_ok=True)
    manifest = []
    for name, (recipe, step_id) in SHOTS.items():
        source = screenshot_path(evidence, recipe, step_id)
        size = png_size(source)
        if size != SIZE:
            raise ValueError(f"{source}: {size[0]}x{size[1]}, not {SIZE[0]}x{SIZE[1]}")
        target = output / name
        shutil.copyfile(source, target)
        sha = hashlib.sha256(target.read_bytes()).hexdigest()
        manifest.append({"file": name, "sha256": sha, "width": SIZE[0], "height": SIZE[1], "source_recipe": recipe, "source_step": step_id})
    (output / "manifest.json").write_text(json.dumps({"size": SIZE, "shots": manifest}, indent=2) + "\n", encoding="utf-8")
    return manifest

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("evidence")
    ap.add_argument("output")
    args = ap.parse_args()
    try:
        manifest = collect(args.evidence, args.output)
    except (OSError, ValueError, json.JSONDecodeError) as error:
        print(f"collect-msstore: {error}", file=sys.stderr)
        return 1
    for row in manifest:
        print(f"{row['file']} {row['sha256']}")
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
