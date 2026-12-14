#!/usr/bin/env python3
"""Compare dynamic print values in oracle/native PDFs.

Informational gate helper. Values are located in extracted PDF text runs,
using visual baseline clustering and horizontal comb segmentation. The metric is
per unique manifest value: pass when the closest same-page occurrence is within
one point, misplaced when present elsewhere or farther away, missing when absent.
"""

import argparse
import csv
import json
import math
import os
import sys
from concurrent.futures import ProcessPoolExecutor, as_completed

import pymupdf as fitz

EXPECTED_PYMUPDF = "1.26.0"
if getattr(fitz, "__version__", None) != EXPECTED_PYMUPDF:
    raise RuntimeError(
        f"compare_values.py requires PyMuPDF {EXPECTED_PYMUPDF}, "
        f"got {getattr(fitz, '__version__', 'unknown')}"
    )

# Comb groups have wide physical separations; ordinary letter and word spacing
# in the print faces is much narrower. Splitting at this gap keeps TIN
# groups, RDO groups, branches, amounts and free text as separate candidates.
COMB_SPLIT_GAP_PT = 12.0
BASELINE_CLUSTER_PT = 2.2
PASS_DISTANCE_PT = 1.0


def norm(text):
    return "".join(text.split())


def numericish(text):
    return any(ch.isdigit() for ch in text) and not any(ch.isalpha() for ch in text)


def extract_segments(pdf_path):
    doc = fitz.open(pdf_path)
    segments = []
    for page_index, page in enumerate(doc):
        chars = []
        for block in page.get_text("rawdict")["blocks"]:
            for line in block.get("lines", []):
                for span in line.get("spans", []):
                    for char in span.get("chars", []):
                        glyph = char["c"]
                        if glyph.isspace():
                            continue
                        x, y = char["origin"]
                        chars.append(
                            {
                                "c": glyph,
                                "x": x,
                                "y": y,
                                "bbox": tuple(char["bbox"]),
                            }
                        )
        chars.sort(key=lambda char: (char["y"], char["x"]))
        clusters = []
        for char in chars:
            if not clusters or abs(char["y"] - clusters[-1]["ymean"]) > BASELINE_CLUSTER_PT:
                clusters.append({"chars": [char], "ys": [char["y"]], "ymean": char["y"]})
            else:
                clusters[-1]["chars"].append(char)
                clusters[-1]["ys"].append(char["y"])
                clusters[-1]["ymean"] = sum(clusters[-1]["ys"]) / len(clusters[-1]["ys"])
        ordinal = 0
        for line_index, cluster in enumerate(clusters):
            ordered = sorted(cluster["chars"], key=lambda char: char["x"])
            current = []
            previous = None
            for char in ordered:
                if previous is not None and char["bbox"][0] - previous["bbox"][2] > COMB_SPLIT_GAP_PT:
                    if current:
                        segments.append(make_segment(current, page_index, ordinal, line_index))
                        ordinal += 1
                    current = []
                current.append(char)
                previous = char
            if current:
                segments.append(make_segment(current, page_index, ordinal, line_index))
                ordinal += 1
    segments.sort(key=lambda seg: (seg["page"], seg["y"], seg["x"]))
    return segments


def make_segment(chars, page_index, ordinal, line_index):
    return {
        "page": page_index,
        "ordinal": ordinal,
        "line_index": line_index,
        "chars": chars,
        "seq": "".join(char["c"] for char in chars),
        "x": chars[0]["x"],
        "y": sum(char["y"] for char in chars) / len(chars),
    }


def occurrence(segment, start, length):
    selected = segment["chars"][start : start + length]
    return {
        "page": segment["page"],
        "ordinal": segment["ordinal"],
        "index": start,
        "x": selected[0]["x"],
        "y": sum(char["y"] for char in selected) / len(selected),
        "segment": segment["seq"],
    }


def boundary_start(sequence, index):
    if index == 0:
        return True
    previous = sequence[index - 1]
    return not (previous.isalnum() or previous in ",.")


def search_segments(candidates, needle):
    found = []
    for segment in candidates:
        sequence = segment["seq"]
        start = 0
        while True:
            index = sequence.find(needle, start)
            if index < 0:
                break
            end = index + len(needle)
            if end <= len(sequence):
                found.append(occurrence(segment, index, len(needle)))
            start = index + 1
    return found


def joined_line_segments(segments):
    grouped = {}
    for segment in segments:
        grouped.setdefault((segment["page"], segment["line_index"]), []).append(segment)
    lines = []
    for (page, line_index), parts in grouped.items():
        chars = []
        for part in sorted(parts, key=lambda item: item["x"]):
            chars.extend(part["chars"])
        chars.sort(key=lambda char: char["x"])
        if not chars:
            continue
        lines.append(
            {
                "page": page,
                "ordinal": 100000 + line_index,
                "line_index": line_index,
                "chars": chars,
                "seq": "".join(char["c"] for char in chars),
                "x": chars[0]["x"],
                "y": sum(char["y"] for char in chars) / len(chars),
            }
        )
    return lines


def dedupe_occurrences(found):
    unique = {}
    for item in found:
        key = (item["page"], round(item["x"], 2), round(item["y"], 2))
        unique.setdefault(key, item)
    return list(unique.values())


def find_single(segments, value):
    needle = norm(value)
    if not needle:
        return []
    direct = search_segments(segments, needle)
    if direct:
        return dedupe_occurrences(direct)
    return dedupe_occurrences(search_segments(joined_line_segments(segments), needle))


def find_occurrences(segments, value):
    parts = [norm(part) for part in value.splitlines() if norm(part)]
    if len(parts) <= 1:
        return find_single(segments, value)
    first = find_single(segments, parts[0])
    matches = []
    for candidate in first:
        current = candidate
        complete = True
        for part in parts[1:]:
            continuations = [
                item
                for item in find_single(segments, part)
                if item["page"] == current["page"]
                and 2.0 < item["y"] - current["y"] < 20.0
                and abs(item["x"] - current["x"]) < 60.0
            ]
            if not continuations:
                complete = False
                break
            current = min(
                continuations,
                key=lambda item: abs(item["x"] - current["x"])
                + abs(item["y"] - current["y"]),
            )
        if complete:
            matches.append(candidate)
    return dedupe_occurrences(matches)


def choose_pair(oracle, native):
    best = None
    for left in oracle:
        for right in native:
            page_delta = abs(left["page"] - right["page"])
            dx = right["x"] - left["x"] if left["page"] == right["page"] else 0.0
            dy = right["y"] - left["y"] if left["page"] == right["page"] else 0.0
            distance = math.hypot(dx, dy) if left["page"] == right["page"] else 1000.0
            cost = distance + page_delta * 1000.0
            key = (cost, distance, abs(dx), abs(dy), left["ordinal"], right["ordinal"])
            item = (key, distance, dx, dy, left, right)
            if best is None or key < best[0]:
                best = item
    _, distance, dx, dy, left, right = best
    return {
        "oracle_page": left["page"] + 1,
        "native_page": right["page"] + 1,
        "oracle_x": left["x"],
        "oracle_y": left["y"],
        "native_x": right["x"],
        "native_y": right["y"],
        "dx": dx,
        "dy": dy,
        "distance": distance,
    }


def compare_sample(job):
    stem, slug, values, oracle_pdf, native_pdf, base_pages = job
    oracle_segments = extract_segments(oracle_pdf)
    native_segments = extract_segments(native_pdf) if os.path.exists(native_pdf) else []
    rows = []
    counts = {"pass": 0, "misplaced": 0, "missing": 0, "oracle_unmatched": 0}
    for value in values:
        oracle_occurrences = find_occurrences(oracle_segments, value)
        native_occurrences = find_occurrences(native_segments, value)
        row = {
            "stem": stem,
            "slug": slug,
            "value": value,
            "oracle_occurrences": len(oracle_occurrences),
            "native_occurrences": len(native_occurrences),
            "zone": "base",
        }
        if not oracle_occurrences:
            row["status"] = "oracle_unmatched"
            counts["oracle_unmatched"] += 1
        elif not native_occurrences:
            row["status"] = "missing"
            counts["missing"] += 1
            row["oracle_page"] = oracle_occurrences[0]["page"] + 1
            row["zone"] = "strip" if oracle_occurrences[0]["page"] >= base_pages else "base"
        else:
            row.update(choose_pair(oracle_occurrences, native_occurrences))
            row["zone"] = "strip" if row["oracle_page"] - 1 >= base_pages else "base"
            if row["oracle_page"] == row["native_page"] and row["distance"] <= PASS_DISTANCE_PT:
                row["status"] = "pass"
                counts["pass"] += 1
            else:
                row["status"] = "misplaced"
                counts["misplaced"] += 1
        rows.append(row)
    return {"stem": stem, "slug": slug, "rows": rows, "counts": counts}


def median(values):
    values = sorted(values)
    if not values:
        return None
    middle = len(values) // 2
    if len(values) % 2:
        return values[middle]
    return (values[middle - 1] + values[middle]) / 2.0


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("oracle_dir")
    parser.add_argument("native_dir")
    parser.add_argument("blank_manifest")
    parser.add_argument("--csv", required=True)
    parser.add_argument("--json", required=True)
    parser.add_argument("--workers", type=int, default=max(1, (os.cpu_count() or 2) // 2))
    args = parser.parse_args()

    manifest_path = os.path.join(args.oracle_dir, "manifest.json")
    manifest = json.load(open(manifest_path))
    blank = json.load(open(args.blank_manifest))
    base_pages = {entry["slug"]: entry["pages"] for entry in blank["artifacts"]}

    jobs = []
    for artifact in manifest["artifacts"]:
        stem = artifact["stem"]
        jobs.append(
            (
                stem,
                artifact["slug"],
                [
                    value
                    for value in artifact["text_values"]
                    if value not in set(artifact.get("text_values_missing", []))
                ],
                os.path.join(args.oracle_dir, artifact["pdf_file"]),
                os.path.join(args.native_dir, f"{stem}.pdf"),
                base_pages.get(artifact["slug"], 10**6),
            )
        )

    reports = []
    with ProcessPoolExecutor(max_workers=args.workers) as pool:
        futures = [pool.submit(compare_sample, job) for job in jobs]
        for future in as_completed(futures):
            reports.append(future.result())
    reports.sort(key=lambda report: report["stem"])

    rows = [row for report in reports for row in report["rows"]]
    totals = {"pass": 0, "misplaced": 0, "missing": 0, "oracle_unmatched": 0}
    for report in reports:
        for key in totals:
            totals[key] += report["counts"][key]

    zone_stats = {}
    for zone in ("base", "strip"):
        misplaced = [
            row for row in rows if row["status"] == "misplaced" and row.get("zone") == zone
        ]
        zone_stats[zone] = {
            "misplaced": len(misplaced),
            "median_dx": median([row["dx"] for row in misplaced]),
            "median_dy": median([row["dy"] for row in misplaced]),
        }

    worst_samples = sorted(
        reports,
        key=lambda report: (
            report["counts"]["missing"],
            report["counts"]["misplaced"],
            report["counts"]["oracle_unmatched"],
        ),
        reverse=True,
    )[:12]

    summary = {
        "extractor": {"pymupdf": EXPECTED_PYMUPDF},
        "samples": len(reports),
        "values": len(rows),
        "totals": totals,
        "zones": zone_stats,
        "pass_distance_pt": PASS_DISTANCE_PT,
        "worst_samples": [
            {"stem": report["stem"], **report["counts"]} for report in worst_samples
        ],
    }

    fieldnames = [
        "stem",
        "slug",
        "value",
        "status",
        "zone",
        "oracle_occurrences",
        "native_occurrences",
        "oracle_page",
        "native_page",
        "oracle_x",
        "oracle_y",
        "native_x",
        "native_y",
        "dx",
        "dy",
        "distance",
    ]
    with open(args.csv, "w", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=fieldnames, extrasaction="ignore")
        writer.writeheader()
        writer.writerows(rows)
    with open(args.json, "w") as handle:
        json.dump({"summary": summary, "reports": reports}, handle, indent=2)

    print(json.dumps(summary, indent=2))
    # Misplacement remains informational because oracle extraction ambiguity and
    # duplicate short numeric strings must not fail the pixel gate. A value that
    # is absent from the native text layer is not extractable for copy or search
    # and is fatal.
    return 1 if summary["totals"]["missing"] else 0


if __name__ == "__main__":
    sys.exit(main())
