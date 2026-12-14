#!/usr/bin/env python3
"""Regression tests for positioned-value extraction and matching."""

import importlib.util
import json
import subprocess
import sys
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


def write_spaced_text_pdf(path, text, pitch=8):
    document = fitz.open()
    page = document.new_page(width=595, height=842)
    x = 50
    for char in text:
        page.insert_text((x, 100), char, fontsize=10)
        x += pitch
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

    def test_comma_is_a_boundary_for_an_alphanumeric_value(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            oracle = root / "oracle.pdf"
            native = root / "native.pdf"
            text = "Taxpayer's Name: DUMMY, SAMPLE TAXPAYER"
            write_text_pdf(oracle, text)
            write_text_pdf(native, text)

            report = compare_values.compare_sample(
                ("planted", "planted", ["DUMMY"], oracle, native, 1)
            )

        self.assertEqual(report["rows"][0]["status"], "pass")

    def test_nested_values_may_share_an_oracle_identical_occurrence(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            oracle = root / "oracle.pdf"
            native = root / "native.pdf"
            for path in (oracle, native):
                document = fitz.open()
                page = document.new_page(width=595, height=842)
                page.insert_text((50, 100), "1", fontsize=10)
                page.insert_text((65, 100), "SPECIAL DEDUCTION", fontsize=10)
                document.save(path)
                document.close()

            report = compare_values.compare_sample(
                ("planted", "planted", ["SPECIAL DEDUCTION", "SPECIAL"], oracle, native, 1)
            )

        self.assertEqual([row["status"] for row in report["rows"]], ["pass", "pass"])

    def test_a_nested_suffix_may_share_the_containing_oracle_occurrence(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            oracle = root / "oracle.pdf"
            native = root / "native.pdf"
            for path in (oracle, native):
                document = fitz.open()
                page = document.new_page(width=595, height=842)
                page.insert_text((50, 100), "SPECIAL DEDUCTION", fontsize=10)
                document.save(path)
                document.close()

            report = compare_values.compare_sample(
                ("planted", "planted", ["SPECIAL DEDUCTION", "DEDUCTION"], oracle, native, 1)
            )

        self.assertEqual([row["status"] for row in report["rows"]], ["pass", "pass"])

    def test_a_numeric_value_may_share_its_containing_punctuated_occurrence(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            oracle = root / "oracle.pdf"
            native = root / "native.pdf"
            for path in (oracle, native):
                document = fitz.open()
                page = document.new_page(width=595, height=842)
                page.insert_text((50, 100), "123-456-788-00000", fontsize=10)
                document.save(path)
                document.close()

            report = compare_values.compare_sample(
                ("planted", "planted", ["123-456-788-00000", "123456788"], oracle, native, 1)
            )

        self.assertEqual([row["status"] for row in report["rows"]], ["pass", "pass"])

    def assert_wrong_printed_form_is_missing(self, value, printed):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            oracle = root / "oracle.pdf"
            native = root / "native.pdf"
            write_text_pdf(oracle, value)
            write_text_pdf(native, printed)

            report = compare_values.compare_sample(
                ("planted", "planted", [value], oracle, native, 1)
            )

        self.assertEqual(report["rows"][0]["status"], "missing")
        self.assertEqual(report["rows"][0]["matched_occurrences"], 0)

    def test_decimal_point_is_significant_in_a_numeric_printed_form(self):
        self.assert_wrong_printed_form_is_missing("1.00", "100")

    def test_grouping_and_decimal_points_are_significant_in_a_numeric_printed_form(self):
        self.assert_wrong_printed_form_is_missing("1,000.00", "100000")

    def test_percent_is_significant_in_a_mixed_printed_form(self):
        self.assert_wrong_printed_form_is_missing("6/10 OF 1%", "6/10 OF 1")

    def test_comma_grouping_cannot_be_inserted_in_a_numeric_printed_form(self):
        self.assert_wrong_printed_form_is_missing("5000", "50,000")

    def test_alphanumeric_printed_form_requires_an_end_boundary(self):
        self.assert_wrong_printed_form_is_missing("SPECIAL", "SPECIALIZED")

    def test_a_numeric_sign_is_significant_in_a_printed_form(self):
        self.assert_wrong_printed_form_is_missing("-100", "100")

    def test_direct_numeric_match_rejects_a_trailing_percent(self):
        self.assert_wrong_printed_form_is_missing("100", "100%")

    def test_direct_numeric_match_rejects_a_trailing_letter(self):
        self.assert_wrong_printed_form_is_missing("100", "100x")

    def test_direct_mixed_match_rejects_a_trailing_percent(self):
        self.assert_wrong_printed_form_is_missing("6/10 OF 1", "6/10 OF 1%")

    def test_direct_alphanumeric_match_rejects_a_trailing_percent(self):
        self.assert_wrong_printed_form_is_missing("ABC", "ABC%")

    def test_direct_numeric_match_rejects_grouping_after_one_digit(self):
        self.assert_wrong_printed_form_is_missing("1", "1,000")

    def test_direct_numeric_match_rejects_grouping_after_three_digits(self):
        self.assert_wrong_printed_form_is_missing("100", "100,000")

    def test_direct_numeric_match_rejects_short_grouping_digits(self):
        self.assert_wrong_printed_form_is_missing("100", "100,00")

    def test_direct_numeric_match_rejects_a_nonzero_decimal_suffix(self):
        self.assert_wrong_printed_form_is_missing("100", "100.99")

    def test_direct_numeric_comb_match_rejects_a_touching_letter_prefix(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            oracle = root / "oracle.pdf"
            native = root / "native.pdf"
            write_spaced_text_pdf(oracle, "100")
            write_spaced_text_pdf(native, "X100")

            report = compare_values.compare_sample(
                ("planted", "planted", ["100"], oracle, native, 1)
            )

        self.assertEqual(report["rows"][0]["status"], "missing")
        self.assertEqual(report["rows"][0]["matched_occurrences"], 0)

    def test_zero_decimal_suffix_is_rejected_for_an_alphanumeric_token(self):
        self.assert_wrong_printed_form_is_missing("WB082", "WB082.00")

    def test_zero_decimal_suffix_is_rejected_for_a_mixed_token(self):
        self.assert_wrong_printed_form_is_missing("6/10 OF 1", "6/10 OF 1.00")

    def test_zero_decimal_suffix_is_rejected_for_plain_text(self):
        self.assert_wrong_printed_form_is_missing("ABC", "ABC.00")

    def test_zero_decimal_suffix_is_rejected_for_a_year(self):
        self.assert_wrong_printed_form_is_missing("2022", "2022.00")

    def test_zero_decimal_suffix_is_rejected_for_a_tin_group(self):
        self.assert_wrong_printed_form_is_missing("123", "123.00")

    def test_direct_numeric_comb_match_rejects_a_point_in_an_unused_slot(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for value, printed in (("2022", ".2022"), ("123", ".123")):
                oracle = root / f"oracle-{value}.pdf"
                native = root / f"native-{value}.pdf"
                write_spaced_text_pdf(oracle, value)
                write_spaced_text_pdf(native, printed)

                report = compare_values.compare_sample(
                    ("planted", "planted", [value], oracle, native, 1)
                )

                self.assertEqual(report["rows"][0]["status"], "missing")
                self.assertEqual(report["rows"][0]["matched_occurrences"], 0)

    def test_direct_numeric_comb_match_rejects_a_leading_grouped_digit(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            oracle = root / "oracle.pdf"
            native = root / "native.pdf"
            write_spaced_text_pdf(oracle, "100")
            write_spaced_text_pdf(native, "1,100")

            report = compare_values.compare_sample(
                ("planted", "planted", ["100"], oracle, native, 1)
            )

        self.assertEqual(report["rows"][0]["status"], "missing")
        self.assertEqual(report["rows"][0]["matched_occurrences"], 0)

    def test_every_multiline_occurrence_line_checks_punctuation_context(self):
        def write_lines(path, suffix):
            document = fitz.open()
            page = document.new_page(width=595, height=842)
            page.insert_text((50, 100), "ABC", fontsize=10)
            page.insert_text((50, 112), "DEF" + suffix, fontsize=10)
            document.save(path)
            document.close()

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            oracle = root / "oracle.pdf"
            native = root / "native.pdf"
            write_lines(oracle, "")
            write_lines(native, "%")

            report = compare_values.compare_sample(
                ("planted", "planted", ["ABC\nDEF"], oracle, native, 1)
            )

        self.assertEqual(report["rows"][0]["status"], "missing")
        self.assertEqual(report["rows"][0]["matched_occurrences"], 0)

    def test_decimal_point_ends_an_integer_amount_token(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            oracle = root / "oracle.pdf"
            native = root / "native.pdf"
            write_text_pdf(oracle, "10000")
            write_text_pdf(native, "10000.00")

            report = compare_values.compare_sample(
                (
                    "planted",
                    "planted",
                    ["10000"],
                    oracle,
                    native,
                    1,
                    {
                        "regions": [
                            {
                                "page": 0,
                                "id": "money-cell",
                                "field_kind": "text",
                                "money": True,
                                "x0": 0.0,
                                "y0": 0.0,
                                "x1": 595.0,
                                "y1": 842.0,
                            }
                        ]
                    },
                )
            )

            self.assertEqual(report["rows"][0]["status"], "pass")

            unscoped = compare_values.compare_sample(
                ("planted", "planted", ["10000"], oracle, native, 1)
            )

            self.assertEqual(unscoped["rows"][0]["status"], "missing")
            self.assertEqual(unscoped["rows"][0]["matched_occurrences"], 0)

    def spaced_segment(self, text, pitch=12.0):
        chars = []
        for index, char in enumerate(text):
            x = index * pitch
            chars.append({"c": char, "bbox": (x, 0.0, x + 4.0, 10.0)})
        return {"seq": text, "chars": chars}

    def test_comb_component_matches_inside_a_continuous_comb(self):
        text = "12345678800000"
        segment = compare_values.alnum_view(self.spaced_segment(text))
        self.assertTrue(compare_values.printed_form_token(segment, 9, 5, "00000"))

    def test_date_comb_components_match_inside_a_continuous_date(self):
        segment = compare_values.alnum_view(self.spaced_segment("07102025"))
        self.assertTrue(compare_values.printed_form_token(segment, 0, 2, "07"))
        self.assertTrue(compare_values.printed_form_token(segment, 2, 2, "10"))
        segment = compare_values.alnum_view(self.spaced_segment("062025"))
        self.assertTrue(compare_values.printed_form_token(segment, 0, 2, "06"))
        segment = compare_values.alnum_view(self.spaced_segment("0620252"))
        self.assertTrue(compare_values.printed_form_token(segment, 0, 2, "06"))

    def test_two_digit_year_suffix_matches_a_split_year_comb(self):
        segment = compare_values.alnum_view(self.spaced_segment("20252"))
        self.assertTrue(compare_values.printed_form_token(segment, 2, 2, "25"))

    def test_zero_matches_a_money_comb_with_an_unextracted_decimal(self):
        chars = [
            {"c": "0", "bbox": (0.0, 0.0, 4.6, 10.0), "source_index": 0},
            {"c": "0", "bbox": (9.5, 0.0, 14.1, 10.0), "source_index": 2},
            {"c": "0", "bbox": (14.1, 0.0, 18.7, 10.0), "source_index": 3},
        ]
        segment = compare_values.alnum_view({"seq": "000", "chars": chars})
        self.assertTrue(compare_values.printed_form_token(segment, 0, 1, "0"))

    def test_short_amount_is_not_a_comb_component(self):
        segment = compare_values.alnum_view(self.spaced_segment("123456"))
        self.assertFalse(compare_values.printed_form_token(segment, 0, 3, "123"))

    def test_atc_matches_after_an_adjacent_table_item_number(self):
        segment = compare_values.alnum_view(self.spaced_segment("13WB082"))
        self.assertTrue(compare_values.printed_form_token(segment, 2, 5, "WB082"))

    def test_money_matches_across_a_preprinted_decimal_mark(self):
        segment = compare_values.alnum_view(self.spaced_segment("50●00"))
        self.assertTrue(compare_values.printed_form_token(segment, 0, 4, "5000"))

    def test_digit_to_percent_spacing_is_not_a_field_gap(self):
        chars = [
            {"c": "1", "bbox": (0.0, 0.0, 4.0, 10.0)},
            {"c": "5", "bbox": (4.0, 0.0, 8.0, 10.0)},
            {"c": "%", "bbox": (10.0, 0.0, 14.0, 10.0)},
        ]
        segment = {"seq": "15%", "chars": chars}
        self.assertTrue(compare_values.token_boundaries(segment, 0, 3, "15%"))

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

    def test_every_duplicate_oracle_occurrence_must_be_printed(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            oracle = root / "oracle.pdf"
            native = root / "native.pdf"
            for path, pages in ((oracle, 2), (native, 1)):
                document = fitz.open()
                for _ in range(pages):
                    page = document.new_page(width=595, height=842)
                    page.insert_text((50, 100), "123", fontsize=10)
                document.save(path)
                document.close()

            report = compare_values.compare_sample(
                ("planted", "planted", ["123"], oracle, native, 2)
            )

        row = report["rows"][0]
        self.assertEqual(row["oracle_occurrences"], 2)
        self.assertEqual(row["native_occurrences"], 1)
        self.assertEqual(row["status"], "missing")
        self.assertEqual(row["missing_occurrences"], 1)
        self.assertEqual(row["oracle_page"], 2)

    def test_every_multiline_occurrence_line_is_scored(self):
        def write_lines(path, second_x):
            document = fitz.open()
            page = document.new_page(width=595, height=842)
            page.insert_text((50, 100), "SAMPLE CONSULTING", fontsize=10)
            page.insert_text((second_x, 112), "SERVICES", fontsize=10)
            document.save(path)
            document.close()

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            oracle = root / "oracle.pdf"
            native = root / "native.pdf"
            write_lines(oracle, 50)
            write_lines(native, 58)

            report = compare_values.compare_sample(
                (
                    "planted",
                    "planted",
                    ["SAMPLE CONSULTING\nSERVICES"],
                    oracle,
                    native,
                    1,
                )
            )

        row = report["rows"][0]
        self.assertEqual(row["status"], "misplaced")
        self.assertEqual(row["distance"], 8.0)
        self.assertEqual(row["oracle_y"], 112.0)
        self.assertEqual(row["native_x"], 58.0)

    def test_misplaced_value_is_fatal_and_exclusions_are_listed(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            oracle_dir = root / "oracle"
            native_dir = root / "native"
            oracle_dir.mkdir()
            native_dir.mkdir()
            write_text_pdf(oracle_dir / "planted.pdf", "123")
            document = fitz.open()
            page = document.new_page(width=595, height=842)
            page.insert_text((54, 100), "123", fontsize=10)
            document.save(native_dir / "planted.pdf")
            document.close()
            (oracle_dir / "manifest.json").write_text(
                json.dumps(
                    {
                        "artifacts": [
                            {
                                "stem": "planted",
                                "slug": "planted",
                                "pdf_file": "planted.pdf",
                                "text_values": ["123", "OMITTED"],
                                "text_values_missing": ["OMITTED"],
                            }
                        ]
                    }
                ),
                encoding="utf-8",
            )
            blank_manifest = root / "blank-manifest.json"
            blank_manifest.write_text(
                json.dumps({"artifacts": [{"slug": "planted", "pages": 1}]}),
                encoding="utf-8",
            )
            out_json = root / "out.json"
            result = subprocess.run(
                [
                    sys.executable,
                    MODULE_PATH,
                    oracle_dir,
                    native_dir,
                    blank_manifest,
                    "--csv",
                    root / "out.csv",
                    "--json",
                    out_json,
                    "--workers",
                    "1",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            summary = json.loads(out_json.read_text(encoding="utf-8"))["summary"]

        self.assertNotEqual(result.returncode, 0, result.stderr + result.stdout)
        self.assertEqual(summary["totals"]["misplaced"], 1)
        self.assertEqual(summary["misplaced_pages"][0]["stem"], "planted")
        self.assertEqual(summary["misplaced_pages"][0]["oracle_page"], 1)
        self.assertEqual(summary["misplaced_locations"][0]["value"], "123")
        self.assertEqual(summary["excluded_text_values_total"], 1)
        self.assertEqual(summary["excluded_text_values"][0]["values"], ["OMITTED"])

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
