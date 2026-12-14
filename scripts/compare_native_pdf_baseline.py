#!/usr/bin/env python3
"""Compare native print PDFs with the committed WebView2 raster baseline.

The command renders every ``<sample-stem>.pdf`` in a directory at 150 dpi with
Ghostscript, compares each page with the matching baseline raster, and writes
JSON and Markdown reports. It also evaluates deliberate wrong-page and
wrong-form controls so a comparator that accepts everything cannot pass.
"""

import argparse
import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

import numpy as np
from PIL import Image

SHIFT_LIMIT = 3
OVER16_MAX = 0.08
MEAN_DIFF_MAX = 12.0
SIZE_TOLERANCE_PX = 3
LATTICE_STEP = 4
GHOSTSCRIPT_TIMEOUT_SECONDS = 120


def read_rgb(path):
    with Image.open(path) as image:
        return np.asarray(image.convert("RGB"), dtype=np.int16)


def natural_key(path):
    return [
        int(part) if part.isdigit() else part.lower()
        for part in re.split(r"(\d+)", Path(path).name)
    ]


def overlap(arr, dx, dy):
    height, width = arr.shape[:2]
    x0 = max(0, dx)
    y0 = max(0, dy)
    x1 = min(width, width + dx)
    y1 = min(height, height + dy)
    return arr[y0:y1, x0:x1]


def diff_at(ref, out, dx, dy):
    # Positive dx/dy means the output is shifted right/down relative to the reference.
    a = overlap(ref, -dx, -dy)
    b = overlap(out, dx, dy)
    rows = min(a.shape[0], b.shape[0])
    cols = min(a.shape[1], b.shape[1])
    if rows <= 0 or cols <= 0:
        return None
    a = a[:rows, :cols]
    b = b[:rows, :cols]
    pixel_diff = np.mean(np.abs(a - b), axis=2, dtype=np.float32)
    return {
        "mean_diff": float(np.mean(pixel_diff)),
        "over16": float(np.count_nonzero(pixel_diff > 16) / pixel_diff.size),
    }


def gray_lattice(array):
    small = array[::LATTICE_STEP, ::LATTICE_STEP]
    return np.mean(small, axis=2, dtype=np.float32)


def shift_error_passes(metrics):
    return metrics["mean_diff"] <= MEAN_DIFF_MAX and metrics["over16"] <= OVER16_MAX


def best_shift(ref, out, limit=SHIFT_LIMIT):
    if ref.shape == out.shape and np.array_equal(ref, out):
        return {"dx": 0, "dy": 0, "mean_diff": 0.0, "over16": 0.0}

    small_ref = gray_lattice(ref)
    small_out = gray_lattice(out)
    best = None
    for dy in range(-limit, limit + 1):
        for dx in range(-limit, limit + 1):
            a = overlap(small_ref, -dx, -dy)
            b = overlap(small_out, dx, dy)
            rows = min(a.shape[0], b.shape[0])
            cols = min(a.shape[1], b.shape[1])
            if rows <= 0 or cols <= 0:
                continue
            value = float(np.mean(np.abs(a[:rows, :cols] - b[:rows, :cols])))
            if best is None or value < best[2]:
                best = (dx, dy, value)
    if best is None:
        return None

    center_dx, center_dy, _ = best
    center_dx *= LATTICE_STEP
    center_dy *= LATTICE_STEP
    # Deliberately do not clamp this window to SHIFT_LIMIT: an exact alignment outside
    # the allowed shift must be found as itself so metrics_pass can reject it, not
    # collapsed onto the nearest in-limit offset.
    x0 = center_dx - LATTICE_STEP
    x1 = center_dx + LATTICE_STEP
    y0 = center_dy - LATTICE_STEP
    y1 = center_dy + LATTICE_STEP

    candidates = []
    for dy in range(y0, y1 + 1):
        for dx in range(x0, x1 + 1):
            exact = diff_at(ref, out, dx, dy)
            if exact is not None:
                candidates.append({"dx": dx, "dy": dy, **exact})
    if not candidates:
        return None
    passing = [candidate for candidate in candidates if shift_error_passes(candidate)]
    ranked = passing or candidates
    return min(
        ranked,
        key=lambda candidate: (
            candidate["mean_diff"],
            candidate["over16"],
            abs(candidate["dx"]) + abs(candidate["dy"]),
        ),
    )


def center_fit_to_reference(ref, out):
    """Center-crop or white-pad whole pixels; never rescale the content."""
    if ref.shape[:2] == out.shape[:2]:
        return out, {"adjusted": False, "width_delta": 0, "height_delta": 0}

    ref_height, ref_width = ref.shape[:2]
    out_height, out_width = out.shape[:2]
    canvas = np.full_like(ref, 255)

    def span(reference_length, output_length):
        if output_length >= reference_length:
            source_start = (output_length - reference_length) // 2
            return source_start, source_start + reference_length, 0, reference_length
        target_start = (reference_length - output_length) // 2
        return 0, output_length, target_start, output_length

    sx0, sx1, tx0, xlen = span(ref_width, out_width)
    sy0, sy1, ty0, ylen = span(ref_height, out_height)
    canvas[ty0 : ty0 + ylen, tx0 : tx0 + xlen] = out[sy0:sy1, sx0:sx1]
    return canvas, {
        "adjusted": True,
        "width_delta": out_width - ref_width,
        "height_delta": out_height - ref_height,
    }


def metrics_pass(metrics, size_within_tolerance=True):
    if metrics is None or not size_within_tolerance:
        return False
    return (
        abs(metrics["dx"]) <= SHIFT_LIMIT
        and abs(metrics["dy"]) <= SHIFT_LIMIT
        and metrics["mean_diff"] <= MEAN_DIFF_MAX
        and metrics["over16"] <= OVER16_MAX
    )


def compare_images(ref_path, out_path):
    ref = read_rgb(ref_path)
    out = read_rgb(out_path)
    fitted, fit = center_fit_to_reference(ref, out)
    size_within_tolerance = (
        abs(fit["width_delta"]) <= SIZE_TOLERANCE_PX
        and abs(fit["height_delta"]) <= SIZE_TOLERANCE_PX
    )
    metrics = best_shift(ref, fitted)
    return {
        "reference": Path(ref_path).name,
        "output": Path(out_path).name,
        "reference_size": [int(ref.shape[1]), int(ref.shape[0])],
        "output_size": [int(out.shape[1]), int(out.shape[0])],
        "fit": fit,
        "size_within_tolerance": size_within_tolerance,
        "metrics": metrics,
        "passes": metrics_pass(metrics, size_within_tolerance),
    }


def load_manifest(path):
    with open(path, encoding="utf-8-sig") as handle:
        manifest = json.load(handle)
    results = manifest.get("results")
    if not isinstance(results, list) or not results:
        raise ValueError("baseline manifest has no results list")
    return results


def index_native_pdfs(directory):
    directory = Path(directory)
    indexed = {}
    duplicates = []
    if directory.is_file() and directory.suffix.lower() == ".pdf":
        pdfs = [directory]
    else:
        pdfs = sorted(directory.rglob("*.pdf"), key=natural_key)
    for pdf in pdfs:
        key = pdf.stem.lower()
        if key in indexed:
            duplicates.append(pdf.name)
        else:
            indexed[key] = pdf
    return indexed, duplicates


def render_pdf(ghostscript, source, target_dir):
    target_dir = Path(target_dir)
    target_dir.mkdir(parents=True, exist_ok=True)
    for old in target_dir.glob("*.png"):
        old.unlink()
    pattern = target_dir / "page-%02d.png"
    command = [
        str(ghostscript),
        "-q",
        "-dBATCH",
        "-dNOPAUSE",
        "-dSAFER",
        "-sDEVICE=png16m",
        "-r150",
        f"-sOutputFile={pattern}",
        str(source),
    ]
    try:
        completed = subprocess.run(
            command,
            capture_output=True,
            text=True,
            timeout=GHOSTSCRIPT_TIMEOUT_SECONDS,
        )
        returncode = completed.returncode
        stdout = completed.stdout[-2000:]
        stderr = completed.stderr[-2000:]
    except subprocess.TimeoutExpired as error:
        def output_text(value):
            if isinstance(value, bytes):
                return value.decode("utf-8", errors="replace")
            return value or ""

        returncode = 124
        stdout = output_text(error.stdout)[-2000:]
        stderr = (output_text(error.stderr) + f"\nGhostscript timed out after {GHOSTSCRIPT_TIMEOUT_SECONDS} seconds")[-2000:]
    pages = sorted(target_dir.glob("page-*.png"), key=natural_key)
    return {
        "returncode": returncode,
        "stdout": stdout,
        "stderr": stderr,
        "pages": pages,
    }


def file_sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def baseline_paths(sample, raster_dir):
    paths = []
    missing = []
    mismatched = []
    for raster in sample.get("rasters", []):
        path = Path(raster_dir) / raster["file"]
        if not path.exists():
            missing.append(raster["file"])
            continue
        expected_hash = raster.get("sha256")
        if expected_hash and file_sha256(path) != expected_hash:
            mismatched.append(raster["file"])
            continue
        paths.append(path)
    return paths, missing, mismatched


def stronger_control(candidates):
    if not candidates:
        return None
    return min(
        candidates,
        key=lambda item: item["metrics"]["mean_diff"] if item["metrics"] else float("inf"),
    )


def control_result(kind, comparison, candidate):
    return {
        "kind": kind,
        "candidate_stem": candidate.get("stem"),
        "candidate_page": Path(comparison["reference"]).name,
        "metrics": comparison["metrics"],
        "passes_threshold": comparison["passes"],
        "rejected": not comparison["passes"],
    }


def wrong_form_candidates(samples, index):
    total = len(samples)
    chosen = []
    seen_slugs = {samples[index].get("slug")}
    for offset in (1, 17, 31, 47, 63):
        candidate = samples[(index + offset) % total]
        if candidate.get("slug") not in seen_slugs:
            chosen.append(candidate)
            seen_slugs.add(candidate.get("slug"))
    return chosen


def compare_samples(samples, raster_dir, native_pdf_dir, work_dir, ghostscript):
    raster_dir = Path(raster_dir)
    work_dir = Path(work_dir)
    pdf_index, duplicates = index_native_pdfs(native_pdf_dir)
    sample_entries = []
    totals = {
        "samples_expected": len(samples),
        "samples_present": 0,
        "samples_passed": 0,
        "samples_failed": 0,
        "pages_expected": 0,
        "pages_rendered": 0,
        "pages_passed": 0,
        "wrong_page_controls": 0,
        "wrong_page_controls_rejected": 0,
        "wrong_form_controls": 0,
        "wrong_form_controls_rejected": 0,
    }

    for index, sample in enumerate(samples):
        stem = sample["stem"]
        refs, missing_rasters, mismatched_rasters = baseline_paths(sample, raster_dir)
        native_pdf = pdf_index.get(stem.lower())
        entry = {
            "stem": stem,
            "slug": sample.get("slug"),
            "expected_pages": len(refs),
            "missing_rasters": missing_rasters,
            "mismatched_rasters": mismatched_rasters,
            "native_pdf": native_pdf.name if native_pdf else None,
            "pages": [],
            "negative_controls": [],
            "errors": [],
        }
        totals["pages_expected"] += len(refs)

        if missing_rasters:
            entry["errors"].append("baseline raster files are missing")
        if mismatched_rasters:
            entry["errors"].append("baseline raster checksums do not match the manifest")
        if native_pdf is None:
            entry["errors"].append("native PDF is missing")
        else:
            totals["samples_present"] += 1

        rendered_pages = []
        if native_pdf is not None:
            render = render_pdf(ghostscript, native_pdf, work_dir / "rendered" / stem)
            rendered_pages = render["pages"]
            entry["ghostscript"] = {
                "returncode": render["returncode"],
                "stdout": render["stdout"],
                "stderr": render["stderr"],
            }
            if render["returncode"] != 0:
                entry["errors"].append("Ghostscript failed")

        entry["rendered_pages"] = len(rendered_pages)
        totals["pages_rendered"] += len(rendered_pages)
        entry["page_count_matches"] = len(refs) == len(rendered_pages)
        if not entry["page_count_matches"]:
            entry["errors"].append("rendered page count does not match baseline")

        for page_index, (ref, out) in enumerate(zip(refs, rendered_pages), start=1):
            comparison = compare_images(ref, out)
            comparison["page"] = page_index
            entry["pages"].append(comparison)
            if comparison["passes"]:
                totals["pages_passed"] += 1

        correct_passed = bool(entry["pages"]) and all(page["passes"] for page in entry["pages"])
        entry["correct_pages_pass"] = correct_passed and entry["page_count_matches"]

        if rendered_pages and refs:
            first_output = rendered_pages[0]
            page_controls = []
            for candidate_page in refs[1:]:
                comparison = compare_images(candidate_page, first_output)
                comparison["candidate_page"] = candidate_page.name
                page_controls.append((comparison, {"stem": stem}))
            best_page_control = stronger_control([item[0] for item in page_controls])
            if best_page_control is not None:
                control = control_result("wrong-page", best_page_control, {"stem": stem})
                entry["negative_controls"].append(control)
                totals["wrong_page_controls"] += 1
                if control["rejected"]:
                    totals["wrong_page_controls_rejected"] += 1

            form_controls = []
            for candidate in wrong_form_candidates(samples, index):
                candidate_refs, candidate_missing, candidate_mismatched = baseline_paths(candidate, raster_dir)
                if candidate_refs and not candidate_missing and not candidate_mismatched:
                    comparison = compare_images(candidate_refs[0], first_output)
                    comparison["candidate_stem"] = candidate["stem"]
                    form_controls.append((comparison, candidate))
            best_form_control = stronger_control([item[0] for item in form_controls])
            if best_form_control is not None:
                candidate_stem = best_form_control.get("candidate_stem")
                control = control_result("wrong-form", best_form_control, {"stem": candidate_stem})
                entry["negative_controls"].append(control)
                totals["wrong_form_controls"] += 1
                if control["rejected"]:
                    totals["wrong_form_controls_rejected"] += 1

        controls = entry["negative_controls"]
        entry["negative_controls_pass"] = bool(controls) and all(control["rejected"] for control in controls)
        entry["passes"] = (
            entry["correct_pages_pass"]
            and not entry["errors"]
        )
        if entry["passes"]:
            totals["samples_passed"] += 1
        else:
            totals["samples_failed"] += 1
        sample_entries.append(entry)

    controls_complete = (
        totals["wrong_page_controls"] == totals["wrong_page_controls_rejected"]
        and totals["wrong_form_controls"] == totals["wrong_form_controls_rejected"]
        and totals["wrong_form_controls"] == len(samples)
    )
    overall_pass = (
        totals["samples_expected"] == totals["samples_present"] == totals["samples_passed"]
        and totals["pages_expected"] == totals["pages_rendered"] == totals["pages_passed"]
        and controls_complete
        and not duplicates
    )
    return {
        "threshold": {
            "shift_px": SHIFT_LIMIT,
            "over16_max": OVER16_MAX,
            "mean_diff_max": MEAN_DIFF_MAX,
        },
        "native_pdf_dir": Path(native_pdf_dir).name,
        "duplicates": duplicates,
        "summary": {**totals, "negative_controls_pass": controls_complete, "pass": overall_pass},
        "samples": sample_entries,
    }


def markdown_report(report):
    summary = report["summary"]
    lines = [
        "# Native PDF baseline comparison",
        "",
        f"Overall: {'PASS' if summary['pass'] else 'FAIL'}",
        "",
        f"- Samples present/passed: {summary['samples_present']}/{summary['samples_expected']} present, {summary['samples_passed']} passed",
        f"- Pages passed: {summary['pages_passed']}/{summary['pages_expected']} expected ({summary['pages_rendered']} rendered)",
        f"- Wrong-page controls rejected: {summary['wrong_page_controls_rejected']}/{summary['wrong_page_controls']}",
        f"- Wrong-form controls rejected: {summary['wrong_form_controls_rejected']}/{summary['wrong_form_controls']}",
        f"- Threshold: best shift ±{report['threshold']['shift_px']} px, over16 <= {report['threshold']['over16_max']:.0%}, mean diff <= {report['threshold']['mean_diff_max']:.0f}",
        "",
        "| sample | pages | passed | worst mean diff | worst over16 | wrong-page control | wrong-form control | status |",
        "|---|---:|---:|---:|---:|---|---|---|",
    ]
    for sample in report["samples"]:
        metrics = [page["metrics"] for page in sample["pages"] if page["metrics"]]
        worst_mean = max((item["mean_diff"] for item in metrics), default=None)
        worst_over = max((item["over16"] for item in metrics), default=None)
        controls = {control["kind"]: control for control in sample["negative_controls"]}

        def control_text(kind):
            control = controls.get(kind)
            if control is None:
                return "n/a"
            return "rejected" if control["rejected"] else "NOT REJECTED"

        lines.append(
            "| {stem} | {rendered}/{expected} | {passed} | {mean} | {over} | {wp} | {wf} | {status} |".format(
                stem=sample["stem"],
                rendered=sample["rendered_pages"],
                expected=sample["expected_pages"],
                passed=sum(1 for page in sample["pages"] if page["passes"]),
                mean="n/a" if worst_mean is None else f"{worst_mean:.2f}",
                over="n/a" if worst_over is None else f"{worst_over:.1%}",
                wp=control_text("wrong-page"),
                wf=control_text("wrong-form"),
                status="PASS" if sample["passes"] else "FAIL",
            )
        )
    failures = [
        (sample["stem"], error)
        for sample in report["samples"]
        for error in sample["errors"]
    ]
    if failures:
        lines.extend(["", "## Errors"])
        lines.extend(f"- {stem}: {error}" for stem, error in failures)
    lines.append("")
    return "\n".join(lines)


def parse_args(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline-manifest", required=True, help="webview2-print-baseline.json")
    parser.add_argument("--baseline-rasters", required=True, help="directory containing baseline PNG rasters")
    parser.add_argument("--native-pdfs", required=True, help="directory containing one native PDF per sample stem")
    parser.add_argument("--ghostscript", required=True, help="Ghostscript executable used for 150-dpi rasterization")
    parser.add_argument("--work-dir", required=True, help="scratch directory for rendered native pages")
    parser.add_argument("--json-report", required=True)
    parser.add_argument("--markdown-report", required=True)
    return parser.parse_args(argv)


def main(argv=None):
    args = parse_args(argv)
    samples = load_manifest(args.baseline_manifest)
    report = compare_samples(
        samples,
        args.baseline_rasters,
        args.native_pdfs,
        args.work_dir,
        args.ghostscript,
    )
    json_path = Path(args.json_report)
    markdown_path = Path(args.markdown_report)
    json_path.parent.mkdir(parents=True, exist_ok=True)
    markdown_path.parent.mkdir(parents=True, exist_ok=True)
    json_path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    markdown_path.write_text(markdown_report(report), encoding="utf-8")
    print(json.dumps({"pass": report["summary"]["pass"], "json": str(json_path), "markdown": str(markdown_path)}))
    return 0 if report["summary"]["pass"] else 1


if __name__ == "__main__":
    sys.exit(main())
