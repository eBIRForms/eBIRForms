"""The README badges' release-version source."""

import importlib.util
import json
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BADGES = ROOT / "assets" / "badges"
SPEC = importlib.util.spec_from_file_location("make_badges", BADGES / "make_badges.py")
assert SPEC is not None and SPEC.loader is not None
MODULE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MODULE)


class MakeBadgesTests(unittest.TestCase):
    def test_app_version_is_the_workspace_and_nsh_version(self):
        manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
        section = re.search(r"(?ms)^\[workspace\.package\]\n(.*?)(?=^\[|\Z)", manifest)
        workspace = re.search(r'(?m)^version = "([^"]+)"', section.group(1)).group(1)
        nsh = json.loads((ROOT / "nsh" / "nsh.json").read_text(encoding="utf-8"))["version"]
        self.assertEqual(MODULE.workspace_app_version(), workspace)
        self.assertEqual(nsh, workspace)

    def test_committed_version_badge_matches_the_workspace_version(self):
        badge = (BADGES / "version.svg").read_text(encoding="utf-8")
        self.assertIn(f"version: v{MODULE.workspace_app_version()}", badge)


if __name__ == "__main__":
    unittest.main()
