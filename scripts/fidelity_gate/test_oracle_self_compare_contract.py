#!/usr/bin/env python3
"""Non-vacuity regression tests for oracle self-comparison."""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import pymupdf as fitz

SCRIPT = Path(__file__).with_name("test_oracle_self_compare.py")


class OracleSelfCompareContractTest(unittest.TestCase):
    def test_empty_text_values_are_fatal(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            pdf = root / "empty.pdf"
            document = fitz.open()
            document.new_page(width=595, height=842)
            document.save(pdf)
            document.close()
            manifest = {
                "artifacts": [
                    {
                        "stem": "empty",
                        "slug": "empty",
                        "pdf_file": "empty.pdf",
                        "pages": 1,
                        "text_values": [],
                    }
                ]
            }
            manifest_path = root / "manifest.json"
            manifest_path.write_text(json.dumps(manifest), encoding="utf-8")
            result = subprocess.run(
                [
                    sys.executable,
                    SCRIPT,
                    root,
                    manifest_path,
                    "--workers",
                    "1",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
        self.assertNotEqual(result.returncode, 0, result.stderr + result.stdout)
        self.assertIn("must not be empty", result.stderr)


if __name__ == "__main__":
    unittest.main()
