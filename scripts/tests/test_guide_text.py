from __future__ import annotations

import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from scripts.guide_text import (  # noqa: E402
    html_plain_blocks,
    inventory_entries,
    markdown_guide,
    markdown_plain_blocks,
)


class GuideTextTests(unittest.TestCase):
    def test_every_inventory_form_matches_the_guide_text_contract(self):
        entries = inventory_entries()
        self.assertEqual(44, len(entries))
        with_html = 0
        without_html = 0
        for entry in entries:
            frozen_slug = str(entry["frozen_slug"])
            form_id = str(entry["form_id"])
            html_path = ROOT / "html-frozen" / frozen_slug / "guide.html"
            markdown_path = ROOT / "rules" / "forms" / form_id / "guide.md"
            if "guide.html" in entry.get("files", []):
                with_html += 1
                self.assertTrue(html_path.is_file(), f"{frozen_slug}: missing guide.html")
                self.assertTrue(markdown_path.is_file(), f"{form_id}: missing guide.md")
                html = html_path.read_text(encoding="utf-8")
                markdown = markdown_path.read_text(encoding="utf-8")
                with self.subTest(form=form_id, check="generated"):
                    self.assertEqual(markdown_guide(html, str(html_path)), markdown)
                with self.subTest(form=form_id, check="text"):
                    self.assertEqual(
                        html_plain_blocks(html, str(html_path)),
                        markdown_plain_blocks(markdown),
                    )
            else:
                without_html += 1
                self.assertFalse(html_path.exists(), f"{frozen_slug}: unlisted guide.html")
                self.assertFalse(markdown_path.exists(), f"{form_id}: guide.md without guide.html")
        self.assertEqual(34, with_html)
        self.assertEqual(10, without_html)

    def test_markdown_escapes_are_literal_text(self):
        markdown = "# Heading \\[one\\]\n\n1\\. First \\\\*literal\\\\*\n"
        self.assertEqual(["Heading [one]", "1. First \\*literal\\*"], markdown_plain_blocks(markdown))

    def test_table_pipes_are_not_text(self):
        markdown = "| ATC | Nature |\n| --- | --- |\n| II011 | Income |\n"
        self.assertEqual(["ATC", "Nature", "II011", "Income"], markdown_plain_blocks(markdown))


if __name__ == "__main__":
    unittest.main()
