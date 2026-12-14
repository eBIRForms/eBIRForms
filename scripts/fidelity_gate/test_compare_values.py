#!/usr/bin/env python3
"""Regression tests for positioned-value extraction and matching."""

import importlib.util
import tempfile
import unittest
from pathlib import Path

import pymupdf as fitz

MODULE_PATH = Path(__file__).with_name("compare_values.py")
spec = importlib.util.spec_from_file_location("compare_values", MODULE_PATH)
compare_values = importlib.util.module_from_spec(spec)
spec.loader.exec_module(compare_values)

CAPTION_MODULE_PATH = Path(__file__).with_name("compare_blank_captions.py")
caption_spec = importlib.util.spec_from_file_location(
    "compare_blank_captions", CAPTION_MODULE_PATH
)
compare_blank_captions = importlib.util.module_from_spec(caption_spec)
caption_spec.loader.exec_module(compare_blank_captions)


def write_text_pdf(path, text):
    document = fitz.open()
    page = document.new_page(width=595, height=842)
    page.insert_text((50, 100), text, fontsize=10)
    document.save(path)
    document.close()


class CompareValuesTest(unittest.TestCase):
    def test_omitted_short_value_inside_a_longer_one_is_missing(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            oracle = root / "oracle.pdf"
            native = root / "native.pdf"
            write_text_pdf(oracle, "123456 123")
            write_text_pdf(native, "123456")

            report = compare_values.compare_sample(
                ("planted", "planted", ["123456", "123"], oracle, native, 1)
            )

        rows = {row["value"]: row for row in report["rows"]}
        self.assertEqual(rows["123456"]["status"], "pass")
        self.assertEqual(rows["123"]["status"], "missing")
        self.assertEqual(report["counts"]["missing"], 1)

    def test_numeric_token_cannot_cross_a_physical_field_gap(self):
        text = "1200000.00"
        chars = []
        x = 0.0
        for index, char in enumerate(text):
            chars.append({"c": char, "bbox": (x, 0.0, x + 4.0, 10.0)})
            x += 4.0
            if index == 5:
                x += 3.5
        segment = {"seq": text, "chars": chars}

        self.assertTrue(compare_values.token_boundaries(segment, 0, 6, "120000"))
        self.assertFalse(compare_values.token_boundaries(segment, 0, 7, "1200000"))

    def test_each_native_occurrence_is_consumed_once(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            oracle = root / "oracle.pdf"
            native = root / "native.pdf"
            write_text_pdf(oracle, "123")
            write_text_pdf(native, "123")

            report = compare_values.compare_sample(
                ("planted", "planted", ["123", "123"], oracle, native, 1)
            )

        self.assertEqual(
            [row["status"] for row in report["rows"]],
            ["pass", "missing"],
        )

    def test_missing_blank_caption_text_is_rejected(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            oracle = root / "oracle.pdf"
            native = root / "native.pdf"
            write_text_pdf(oracle, "BIR FORM Caption")
            write_text_pdf(native, "BIR FORM")
            report = compare_blank_captions.compare_file(oracle, native)

        self.assertFalse(report["pass"])
        self.assertEqual(report["missing"], ["Caption"])


if __name__ == "__main__":
    unittest.main()
