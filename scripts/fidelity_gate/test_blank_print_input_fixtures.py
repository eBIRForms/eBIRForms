#!/usr/bin/env python3
"""Contract tests for the committed blank PrintState inputs."""

import json
import unittest
from pathlib import Path

FIXTURES = Path(__file__).with_name("blank-print-input")


class BlankPrintInputFixtureTest(unittest.TestCase):
    def test_fixtures_are_real_nonempty_print_states(self):
        paths = sorted(FIXTURES.glob("*.print-input.json"))
        self.assertEqual(len(paths), 44)
        for path in paths:
            with self.subTest(fixture=path.name):
                fixture = json.loads(path.read_text())
                self.assertEqual(fixture["writer"], "screen_form_module::print_map + PrintState")
                self.assertFalse(fixture["receipt_page"])
                self.assertFalse(fixture["test_send"])
                print_map = fixture["print_map_fields"]
                self.assertIsInstance(print_map, dict)
                self.assertGreater(len(print_map), 0)
                self.assertEqual(fixture["print_state"]["print_map"], print_map)
                self.assertEqual(fixture["stem"], fixture["slug"])
                self.assertIsInstance(fixture["draft"], dict)
                zero_keys = fixture["print_zero_default_keys"]
                self.assertEqual(zero_keys, sorted(set(zero_keys)))
                for key in zero_keys:
                    self.assertIn(key, print_map)
                    self.assertIn(print_map[key], ("0", "0.00"))

    def test_no_fixture_is_an_empty_blank_map(self):
        for path in FIXTURES.glob("*.print-input.json"):
            fixture = json.loads(path.read_text())
            self.assertTrue(any(str(value).strip() for value in fixture["print_map_fields"].values()))


if __name__ == "__main__":
    unittest.main()
