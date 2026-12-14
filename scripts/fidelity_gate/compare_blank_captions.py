#!/usr/bin/env python3
"""Check that blank-form caption text is extractable from native PDFs."""

import argparse
import collections
import json
import os
import re
import sys

import pymupdf as fitz

EXPECTED_PYMUPDF = "1.26.0"
if getattr(fitz, "__version__", None) != EXPECTED_PYMUPDF:
    raise RuntimeError(
        f"compare_blank_captions.py requires PyMuPDF {EXPECTED_PYMUPDF}, "
        f"got {getattr(fitz, '__version__', 'unknown')}"
    )


def extracted_text(pdf_path):
    with fitz.open(pdf_path) as document:
        return "".join(page.get_text("text") for page in document)


def alphabetic_tokens(text):
    return collections.Counter(re.findall(r"[^\W\d_]+", text))


def compare_file(oracle_pdf, native_pdf):
    oracle = alphabetic_tokens(extracted_text(oracle_pdf))
    native = alphabetic_tokens(extracted_text(native_pdf))
    missing = sorted((oracle - native).elements())
    extra = sorted((native - oracle).elements())
    return {
        "oracle_tokens": sum(oracle.values()),
        "native_tokens": sum(native.values()),
        "missing": missing,
        "extra": extra,
        "pass": not missing and not extra,
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("oracle_dir")
    parser.add_argument("native_dir")
    parser.add_argument("--json", required=True)
    args = parser.parse_args()

    with open(os.path.join(args.oracle_dir, "manifest.json"), encoding="utf-8") as handle:
        manifest = json.load(handle)
    reports = []
    for artifact in manifest["artifacts"]:
        stem = artifact["stem"]
        report = compare_file(
            os.path.join(args.oracle_dir, artifact["pdf_file"]),
            os.path.join(args.native_dir, f"{stem}.pdf"),
        )
        report["stem"] = stem
        reports.append(report)

    failing = [report["stem"] for report in reports if not report["pass"]]
    summary = {
        "extractor": {"pymupdf": EXPECTED_PYMUPDF},
        "samples": len(reports),
        "pass": sum(report["pass"] for report in reports),
        "missing_tokens": sum(len(report["missing"]) for report in reports),
        "extra_tokens": sum(len(report["extra"]) for report in reports),
        "failing_samples": failing,
    }
    with open(args.json, "w", encoding="utf-8") as handle:
        json.dump({"summary": summary, "reports": reports}, handle, indent=2)
    print(json.dumps(summary, indent=2))
    return 0 if summary["pass"] == summary["samples"] else 1


if __name__ == "__main__":
    sys.exit(main())
