"""Compare two e2e tour runs picture by picture (the before-and-after look).

Two run folders in (the runner's evidence directories, each holding one folder per recipe with
NNN-sN.png screenshots), a table out: one line per pair that exists in both, the screen, whether it
is identical, the differing-pixel count and the bounding box of the differences. For each differing
pair a side-by-side picture is written. Needs Pillow (`uv run -q --no-project --with 'pillow>=11.1'
python scripts/e2e/compare_shots.py BEFORE AFTER [--out DIR] [--mask-top N] [--mask-bottom N]
[--allow-diff] [--proof PAIR...]`, the same way the icons recipe fetches it). Exits 1 when anything differs
(--allow-diff keeps the old exit-0-always behaviour); --out is refused inside either input folder.

Noise: the status bar strip at the top carries the clock, the bottom strip carries toasts:
`--mask-top N` / `--mask-bottom N` ignore those rows in the comparison (never in the pictures).
Toasts and the text caret still differ run to run: read small counts in their area as noise,
not layout. `--proof PAIR...` audits only the declared proof pairs or recipe folders rather than regressing
the run: visual differences are allowed, but a before capture pixel-identical to its after partner fails and both
files are named; a declared pair missing from either run, unreadable, or differing in pixel size also fails. Pictures
outside the declaration, including pictures present in only one run, do not fail proof mode.
"""

import argparse
import json
import os
import sys

from PIL import Image, ImageChops


def collect(root):
    """Every screenshot of a run folder keyed by its path relative to the run folder (slice
    subfolders keep their names, so nothing collides); failure.png is not a tour picture."""
    shots = {}
    for dirpath, _dirs, files in os.walk(root):
        for name in sorted(files):
            if not name.endswith(".png") or name == "failure.png":
                continue
            full = os.path.join(dirpath, name)
            shots.setdefault(os.path.relpath(full, root).replace(os.sep, "/"), full)
    return shots


def compare_pair(before_path, after_path, mask_top=0, mask_bottom=0):
    with Image.open(before_path) as before_image, Image.open(after_path) as after_image:
        a = before_image.convert("RGBA")
        b = after_image.convert("RGBA")
    if a.size != b.size:
        return {"same_size": False, "size_before": list(a.size), "size_after": list(b.size)}
    diff = ImageChops.difference(a, b)
    width, height = diff.size
    if mask_top:
        diff.paste(Image.new("RGBA", (width, min(mask_top, height))), (0, 0))
    if mask_bottom:
        top = max(height - mask_bottom, 0)
        diff.paste(Image.new("RGBA", (width, height - top)), (0, top))
    # a pixel differs when ANY band differs (luminance misses small single-channel moves);
    # the alpha band is opaque in every window capture, so RGB carries the whole picture.
    # NB: getbbox() on an RGBA image keys on the alpha band only, which is why the box
    # comes from the per-band maximum, not the diff image itself.
    bands = diff.split()
    extrema = bands[0]
    for band in bands[1:3]:
        extrema = ImageChops.lighter(extrema, band)
    bbox = extrema.getbbox()
    if not bbox:
        return {"same_size": True, "identical": True, "diff_pixels": 0}
    nonzero = sum(extrema.histogram()[1:])
    return {"same_size": True, "identical": False, "diff_pixels": nonzero, "bbox": list(bbox),
            "diff_fraction": round(nonzero / (width * height), 6)}


def side_by_side(before_path, after_path, out_path):
    with Image.open(before_path) as before_image, Image.open(after_path) as after_image:
        a = before_image.convert("RGB")
        b = after_image.convert("RGB")
    width, height = a.size
    gap = 8
    canvas = Image.new("RGB", (width * 2 + gap, height), (200, 40, 40))
    canvas.paste(a, (0, 0))
    canvas.paste(b, (width + gap, 0))
    canvas.save(out_path)
    return out_path


def recipe_evidence_folder(root, recipe):
    """The run-relative evidence folder of one report row, including one an older runner did not record."""
    folder = recipe.get("evidence_folder")
    if isinstance(folder, str) and folder:
        return folder.replace("\\", "/")
    name = recipe.get("name")
    if not isinstance(name, str) or not name:
        return None
    try:
        entries = os.listdir(root)
    except OSError:
        return None
    matches = []
    for entry in entries:
        prefix, separator, rest = entry.partition("-")
        if separator and prefix.isdigit() and rest == name and os.path.isdir(os.path.join(root, entry)):
            matches.append(entry)
    return matches[0] if len(matches) == 1 else None


def report_capture_warnings(root):
    """Capture warnings the runner recorded as `(run-relative key, warning)` pairs.

    A missing capture has no PNG path in the receipt. Its recipe's evidence folder is still enough for a folder-scoped
    proof declaration, so keep the warning instead of dropping it.
    """
    report_path = os.path.join(root, "report.json")
    try:
        with open(report_path, encoding="utf-8") as fh:
            report = json.load(fh)
    except (OSError, json.JSONDecodeError):
        return []
    warnings = []
    for recipe in report.get("recipes") or []:
        if not isinstance(recipe, dict):
            continue
        folder = recipe_evidence_folder(root, recipe)
        for warning in recipe.get("capture_warnings") or []:
            if not isinstance(warning, dict):
                continue
            capture = warning.get("capture")
            text = warning.get("warning")
            if text:
                key = str(capture).replace("\\", "/") if capture else folder
                if key:
                    warnings.append((str(key), str(text)))
    return warnings


def declaration_matches(key, declaration):
    """Whether one run-relative shot key is the declared pair or inside the declared recipe folder."""
    declaration = declaration.rstrip("/")
    return key == declaration or key.startswith(declaration + "/")


def capture_warning_problems(before_root, after_root, declared):
    """Proof failures for runner capture warnings touching a declared pair."""
    problems = []
    for label, root in (("before", before_root), ("after", after_root)):
        for capture, warning in sorted(report_capture_warnings(root)):
            if any(declaration_matches(capture, declared_item) for declared_item in declared):
                problems.append(f"{capture}: capture-size warning in the {label} run: {warning}")
    return problems


def compare_runs(before_root, after_root, out_dir=None, mask_top=0, mask_bottom=0, proof=None):
    for root in (before_root, after_root):
        if not os.path.isdir(root):
            raise ValueError(f"input folder is not readable: {root}")
    before, after = collect(before_root), collect(after_root)
    if not before or not after:
        raise ValueError("nothing to compare: both tour runs need at least one screenshot")
    generated = []
    if out_dir:
        os.makedirs(out_dir, exist_ok=True)
        manifest = os.path.join(out_dir, "compare.json")
        if os.path.isfile(manifest):
            try:
                with open(manifest) as fh:
                    old_generated = json.load(fh).get("generated", [])
            except (OSError, json.JSONDecodeError):
                old_generated = []
            out_real = os.path.realpath(out_dir)
            for name in old_generated:
                stale = os.path.realpath(os.path.join(out_dir, name))
                if stale.startswith(out_real + os.sep) and os.path.isfile(stale):
                    os.remove(stale)
    shared = set(before) & set(after)
    declared = {str(pair).replace("\\", "/") for pair in (proof or [])}
    rows = []
    proof_problems = []
    for key in sorted(shared):
        try:
            comparison = compare_pair(before[key], after[key], mask_top, mask_bottom)
        except (OSError, ValueError, SyntaxError, Image.UnidentifiedImageError) as error:
            comparison = {"same_size": False, "unreadable": True, "error": str(error)}
        row = {"pair": key, **comparison}
        rows.append(row)
        if declared and any(declaration_matches(key, item) for item in declared):
            if row.get("unreadable"):
                problem = f"{before[key]} or {after[key]}: declared proof capture is missing or unreadable"
                row["proof_problem"] = problem
                proof_problems.append(problem)
            elif not row.get("same_size"):
                problem = f"{before[key]} or {after[key]}: declared proof captures differ in pixel size"
                row["proof_problem"] = problem
                proof_problems.append(problem)
            elif row.get("identical"):
                problem = f"{before[key]}: pixel-identical to {after[key]}"
                row["proof_problem"] = problem
                proof_problems.append(problem)
        if out_dir and row.get("same_size") and not row.get("identical", True) and not row.get("unreadable"):
            name = key.replace(os.sep, "_").replace("/", "_")
            side_by_side(before[key], after[key], os.path.join(out_dir, name))
            generated.append(name)
    if declared:
        all_keys = set(before) | set(after)
        for item in sorted(declared):
            matching = sorted(key for key in all_keys if declaration_matches(key, item))
            if not matching:
                proof_problems.append(
                    f"{item}: declared proof pair is missing from the before run, the after run, or both")
                continue
            for key in matching:
                if key not in shared:
                    side = "after" if key in before else "before"
                    proof_problems.append(f"{key}: declared proof pair is missing from the {side} run")
        proof_problems.extend(capture_warning_problems(before_root, after_root, declared))
    result = {"rows": rows,
              "only_before": sorted(set(before) - set(after)),
              "only_after": sorted(set(after) - set(before)),
              "generated": generated,
              "proof_problems": proof_problems}
    if out_dir:
        with open(os.path.join(out_dir, "compare.json"), "w") as fh:
            json.dump(result, fh, indent=1)
    return result


def main(argv=None):
    parser = argparse.ArgumentParser(description="Compare two e2e tour run folders picture by picture.")
    parser.add_argument("before")
    parser.add_argument("after")
    parser.add_argument("--out")
    parser.add_argument("--mask-top", type=int, default=0)
    parser.add_argument("--mask-bottom", type=int, default=0)
    parser.add_argument("--allow-diff", action="store_true",
                        help="exit 0 even when pairs differ (the old behaviour)")
    parser.add_argument("--proof", nargs="+", metavar="PAIR",
                        help="audit only these declared pair paths or recipe folders; a pixel-identical pair fails")
    args = parser.parse_args(argv)
    if args.out:
        out = os.path.normcase(os.path.realpath(args.out))
        for path in (args.before, args.after):
            root = os.path.normcase(os.path.realpath(path))
            if out == root or out.startswith(root + os.sep):
                parser.error("--out must not be inside an input folder")
    try:
        result = compare_runs(args.before, args.after, args.out, args.mask_top, args.mask_bottom, proof=args.proof)
    except ValueError as error:
        parser.error(str(error))
    print(f"{'pair':48s} {'result':10s} {'diff-px':>9s}  box")
    for row in result["rows"]:
        tag = "UNREADABLE" if row.get("unreadable") else (
            "identical" if row.get("identical") else ("differs" if row.get("same_size") else "SIZE-DIFF"))
        print(f"{row['pair']:48s} {tag:10s} {row.get('diff_pixels', 0):>9d}  {row.get('bbox', '-')}")
    if result["only_before"] or result["only_after"]:
        print(f"only before: {len(result['only_before'])}, only after: {len(result['only_after'])}")
    for problem in result["proof_problems"]:
        print("FAIL  " + problem)
    differs = any(not r.get("identical") for r in result["rows"]) or result["only_before"] or result["only_after"]
    if args.proof:
        return 1 if result["proof_problems"] else 0
    return 0 if (args.allow_diff or not differs) else 1


if __name__ == "__main__":
    sys.exit(main())
