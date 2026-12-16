#!/usr/bin/env python3
"""One-to-one positioned comparison of zero glyphs in blank PDFs.

Blank zero defaults repeat the same text in hundreds of boxes, so comparing
unique values cannot prove that every printed zero box survived. This compares
every extracted zero-glyph ink position, one oracle glyph to at most one native
glyph. Oracle self-comparison is exact; an oracle position with no matching
native glyph is fatal because repeated identical zeros otherwise hide omitted
boxes. An unmatched native zero is fatal too because repeated identical zeros
otherwise hide stray added content. A sample with no pages or no matched zero
glyphs is fatal too, so an empty extraction cannot pass vacuously.
"""

import argparse
import collections
import concurrent.futures
import json
import math
import os
import sys

import compare_values

PASS_DISTANCE_PT = 1.5


def zero_points(pdf_path):
    points = collections.defaultdict(list)
    for segment in compare_values.extract_segments(pdf_path):
        for char in segment["chars"]:
            if char["c"] != "0":
                continue
            x0, y0, x1, y1 = char["bbox"]
            points[segment["page"]].append(((x0 + x1) / 2.0, (y0 + y1) / 2.0))
    for page_points in points.values():
        page_points.sort(key=lambda point: (point[1], point[0]))
    return points


def compare_file(oracle_pdf, native_pdf):
    oracle = zero_points(oracle_pdf)
    native = zero_points(native_pdf)
    pages = {}
    missing = []
    extra = []
    distances = []
    for page in sorted(set(oracle) | set(native)):
        available = list(native.get(page, []))
        page_missing = []
        matched = 0
        for point in oracle.get(page, []):
            if not available:
                page_missing.append({"x": point[0], "y": point[1]})
                continue
            distance, index = min(
                (math.hypot(point[0] - candidate[0], point[1] - candidate[1]), candidate_index)
                for candidate_index, candidate in enumerate(available)
            )
            if distance <= PASS_DISTANCE_PT:
                matched += 1
                distances.append(distance)
                available.pop(index)
            else:
                page_missing.append({"x": point[0], "y": point[1], "nearest_distance": distance})
        page_extra = [{"x": point[0], "y": point[1]} for point in available]
        pages[str(page + 1)] = {
            "oracle_zero_glyphs": len(oracle.get(page, [])),
            "native_zero_glyphs": len(native.get(page, [])),
            "matched": matched,
            "missing": len(page_missing),
            "extra": len(page_extra),
        }
        for item in page_missing:
            missing.append({"page": page + 1, **item})
        for item in page_extra:
            extra.append({"page": page + 1, **item})
    total_matched = sum(page["matched"] for page in pages.values())
    return {
        "pass": not missing and not extra and bool(pages) and total_matched > 0,
        "pages": pages,
        "missing": missing,
        "extra": extra,
        "median_match_distance": compare_values.median(distances),
        "max_match_distance": max(distances) if distances else None,
    }


def compare_task(task):
    stem, oracle_pdf, native_pdf = task
    return stem, compare_file(oracle_pdf, native_pdf)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("blank_oracle")
    parser.add_argument("native_blank")
    parser.add_argument("--json", required=True)
    parser.add_argument("--workers", type=int, default=max(1, (os.cpu_count() or 2) // 2))
    args = parser.parse_args()

    names = sorted(name for name in os.listdir(args.blank_oracle) if name.endswith(".pdf"))
    tasks = [
        (
            name[:-4],
            os.path.join(args.blank_oracle, name),
            os.path.join(args.native_blank, name),
        )
        for name in names
    ]
    with concurrent.futures.ProcessPoolExecutor(max_workers=args.workers) as pool:
        reports = list(pool.map(compare_task, tasks))
    totals = collections.Counter()
    per_form_pages = {}
    failing = []
    for stem, report in reports:
        for page in report["pages"].values():
            totals.update(page)
        per_form_pages[stem] = report["pages"]
        if not report["pass"]:
            failing.append(stem)
    result = {
        "samples": len(reports),
        "pass_distance_pt": PASS_DISTANCE_PT,
        "totals": dict(totals),
        "median_match_distance": compare_values.median(
            [report["median_match_distance"] for _, report in reports if report["median_match_distance"] is not None]
        ),
        "max_match_distance": max(
            (report["max_match_distance"] or 0.0 for _, report in reports),
            default=0.0,
        ),
        "per_form_pages": per_form_pages,
        "failing_samples": failing,
        "reports": [
            {
                "stem": stem,
                "missing": report["missing"],
                "extra": report["extra"],
            }
            for stem, report in reports
        ],
    }
    with open(args.json, "w", encoding="utf-8") as handle:
        json.dump(result, handle, indent=2)
        handle.write("\n")
    print(json.dumps({key: value for key, value in result.items() if key != "reports"}, indent=2))
    return 1 if not reports or failing or totals["missing"] or totals["extra"] else 0


if __name__ == "__main__":
    sys.exit(main())
