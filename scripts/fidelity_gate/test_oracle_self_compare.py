#!/usr/bin/env python3
"""Regression gate: every printed value in the oracle must match itself.

This is not a tautological byte comparison. It runs the same positioned text
extraction and matching pipeline used for native PDFs. A perfect renderer must
therefore start from 100% oracle-self recall; any lower result means the value
matcher cannot represent a printed form that WebKit actually produced.
"""

import argparse
import collections
import json
import os
import sys
from concurrent.futures import ProcessPoolExecutor

import compare_values

PINNED_ROW_COUNTS = {
    44: 724,
    80: 3593,
}


def self_jobs(oracle_dir, blank_manifest, cell_scope_dir=None):
    with open(os.path.join(oracle_dir, "manifest.json"), encoding="utf-8") as handle:
        manifest = json.load(handle)
    with open(blank_manifest, encoding="utf-8") as handle:
        blank = json.load(handle)
    base_pages = {entry["slug"]: entry["pages"] for entry in blank["artifacts"]}
    jobs = []
    for artifact in manifest["artifacts"]:
        values = compare_values.included_text_values(artifact)
        pdf_path = os.path.join(oracle_dir, artifact["pdf_file"])
        jobs.append(
            (
                artifact["stem"],
                artifact["slug"],
                values,
                pdf_path,
                pdf_path,
                base_pages.get(artifact["slug"], 10**6),
                compare_values.artifact_filled_sheet_scope(
                    cell_scope_dir, artifact["stem"], artifact["slug"]
                ),
            )
        )
    return jobs


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("oracle_dir")
    parser.add_argument("blank_manifest")
    parser.add_argument("--workers", type=int, default=max(1, (os.cpu_count() or 2) // 2))
    parser.add_argument("--json")
    parser.add_argument("--cell-scope-dir")
    args = parser.parse_args()

    jobs = self_jobs(args.oracle_dir, args.blank_manifest, args.cell_scope_dir)
    with ProcessPoolExecutor(max_workers=args.workers) as pool:
        reports = list(pool.map(compare_values.compare_sample, jobs))
    totals = collections.Counter()
    rows = []
    for report in reports:
        totals.update(report["counts"])
        rows.extend(report["rows"])
    result = {
        "samples": len(reports),
        "values": len(rows),
        "totals": dict(totals),
    }
    if args.json:
        with open(args.json, "w", encoding="utf-8") as handle:
            json.dump(result, handle, indent=2, sort_keys=True)
            handle.write("\n")
    print(json.dumps(result, indent=2, sort_keys=True))
    if not rows:
        print("oracle self-comparison must not be empty", file=sys.stderr)
        return 1
    expected_rows = PINNED_ROW_COUNTS.get(len(jobs))
    if expected_rows is not None and len(rows) != expected_rows:
        print(
            f"oracle self-comparison has {len(rows)} values, expected pinned count {expected_rows}",
            file=sys.stderr,
        )
        return 1
    expected = {
        "pass": len(rows),
        "misplaced": 0,
        "missing": 0,
        "oracle_unmatched": 0,
    }
    if dict(totals) != expected:
        print("oracle self-comparison must pass every printed value", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
