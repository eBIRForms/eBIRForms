#!/usr/bin/env python3
"""Regression tests for positioned blank-zero comparison."""

import importlib.util
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import pymupdf as fitz

MODULE_PATH = Path(__file__).with_name("compare_blank_zero_glyphs.py")
spec = importlib.util.spec_from_file_location("compare_blank_zero_glyphs", MODULE_PATH)
compare_blank_zero_glyphs = importlib.util.module_from_spec(spec)
spec.loader.exec_module(compare_blank_zero_glyphs)


def write_zero_pdf(path, positions):
    document = fitz.open()
    page = document.new_page(width=595, height=842)
    for x, y in positions:
        page.insert_text((x, y), "0", fontsize=10)
    document.save(path)
    document.close()


class CompareBlankZeroGlyphsTest(unittest.TestCase):
    def test_self_comparison_is_exact(self):
        with tempfile.TemporaryDirectory() as temporary:
            pdf = Path(temporary) / "zeros.pdf"
            write_zero_pdf(pdf, [(50, 100), (65, 100), (80, 200)])
            report = compare_blank_zero_glyphs.compare_file(pdf, pdf)
        self.assertTrue(report["pass"])
        self.assertEqual(report["pages"]["1"]["matched"], 3)
        self.assertEqual(report["pages"]["1"]["missing"], 0)
        self.assertEqual(report["pages"]["1"]["extra"], 0)

    def test_omitted_zero_is_fatal_even_when_another_zero_is_on_the_page(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            oracle = root / "oracle.pdf"
            native = root / "native.pdf"
            write_zero_pdf(oracle, [(50, 100), (120, 100)])
            write_zero_pdf(native, [(50, 100)])
            report = compare_blank_zero_glyphs.compare_file(oracle, native)
        self.assertFalse(report["pass"])
        self.assertEqual(len(report["missing"]), 1)
        self.assertEqual(report["missing"][0]["page"], 1)

    def test_each_native_zero_is_consumed_once(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            oracle = root / "oracle.pdf"
            native = root / "native.pdf"
            write_zero_pdf(oracle, [(50, 100), (62, 100)])
            write_zero_pdf(native, [(50, 100)])
            report = compare_blank_zero_glyphs.compare_file(oracle, native)
        self.assertFalse(report["pass"])
        self.assertEqual(report["pages"]["1"]["matched"], 1)
        self.assertEqual(report["pages"]["1"]["missing"], 1)

    def test_a_stray_native_zero_is_fatal(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            oracle = root / "oracle.pdf"
            native = root / "native.pdf"
            write_zero_pdf(oracle, [(50, 100)])
            write_zero_pdf(native, [(50, 100), (200, 100)])
            report = compare_blank_zero_glyphs.compare_file(oracle, native)
        self.assertFalse(report["pass"])
        self.assertEqual(report["pages"]["1"]["matched"], 1)
        self.assertEqual(report["pages"]["1"]["extra"], 1)
        self.assertEqual(report["extra"][0]["page"], 1)

    def test_empty_zero_pair_is_fatal(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            oracle_dir = root / "oracle"
            native_dir = root / "native"
            oracle_dir.mkdir()
            native_dir.mkdir()
            oracle = oracle_dir / "empty.pdf"
            native = native_dir / "empty.pdf"
            for path in (oracle, native):
                document = fitz.open()
                page = document.new_page(width=595, height=842)
                page.insert_text((50, 100), "ABC", fontsize=10)
                document.save(path)
                document.close()
            report = compare_blank_zero_glyphs.compare_file(oracle, native)
            result = subprocess.run(
                [
                    sys.executable,
                    MODULE_PATH,
                    oracle_dir,
                    native_dir,
                    "--json",
                    root / "out.json",
                    "--workers",
                    "1",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
        self.assertFalse(report["pass"])
        self.assertEqual(report["pages"], {})
        self.assertEqual(report["missing"], [])
        self.assertNotEqual(result.returncode, 0, result.stderr + result.stdout)


if __name__ == "__main__":
    unittest.main()
