"""Settings answers the first tap while the phone's keyboard is up.

A scroll view closes the keyboard on a tap and drops that tap unless it says `keyboardShouldPersistTaps="handled"`.
The headless screen tests have no on-screen keyboard, so this reads the page's source.
"""
from pathlib import Path
import re
import unittest


SETTINGS = Path(__file__).resolve().parents[2] / "nsh/screens/settings/Settings.tsx"


class SettingsFirstTapTest(unittest.TestCase):
    def test_every_scroll_of_settings_hands_a_tap_to_what_was_tapped(self):
        scrolls = re.findall(r"<Scroll\b[^>]*>", SETTINGS.read_text(encoding="utf-8"))
        self.assertEqual(len(scrolls), 3, "the page, the section list and the rail")
        for scroll in scrolls:
            self.assertIn('keyboardShouldPersistTaps="handled"', scroll)


if __name__ == "__main__":
    unittest.main()
