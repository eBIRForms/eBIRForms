import unittest
from pathlib import Path


class LegacyMigrationDocsTest(unittest.TestCase):
    def test_unreadable_device_store_settings_limit_is_written_down(self):
        text = " ".join(Path(__file__).parents[2].joinpath("docs/legacy-ebirforms-migration.md").read_text().split())
        self.assertIn("device store was unreadable", text)
        self.assertIn("not copied back", text)
        self.assertIn("room-scoped fallback", text)


if __name__ == "__main__":
    unittest.main()
