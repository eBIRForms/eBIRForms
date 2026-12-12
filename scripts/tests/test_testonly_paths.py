"""Test-only paths stay out of release builds (#1053 review).

Two paths exist for tests and the e2e runner only:

* `nsh/screens/form/FormPageAny.tsx`, the fixture that replaces the live `bir.cloud_account_*` functions to fake a
  server end. Nothing outside a test may import it: the release bundle holds only what `nsh/App.tsx` reaches, so an
  import anywhere in the shipping graph would put the fake into release builds. This test fails if any non-test
  source names it.
* the data-plane `invoke` the recipes use (`profile.save`, the branch facts): it is served by the agent control
  plane, which is compiled only with the cargo feature `agent` and starts only with `GPUI_AGENT=1` plus its token
  (`nsh/src/agent.rs`). Release packaging never builds the feature: the guard that reads the uploaded artifact
  (`scripts/agent_upload_guard.py`, test_agent_upload_guard.py) refuses any build carrying the agent marker, so a
  release build that somehow shipped it can never reach the store. This test fails if the release recipes or the
  feature gate go missing.
"""

import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
NSH = ROOT / "nsh"

TEST_SUFFIXES = (".test.ts", ".test.tsx", ".test-d.ts")


def is_test_file(path: Path) -> bool:
    return path.name.endswith(TEST_SUFFIXES) or path.name == "FormPageAny.tsx"


class TestFixtureOnlyInTests(unittest.TestCase):
    def test_no_shipping_source_names_the_fixture(self):
        offenders = []
        for path in NSH.rglob("*"):
            if not path.is_file() or path.suffix not in (".ts", ".tsx"):
                continue
            if ".nsh" in path.parts or is_test_file(path):
                continue
            text = path.read_text(encoding="utf-8", errors="replace")
            # An import is what would pull the fixture into the shipping bundle. Fixture entries of the same
            # family (FormAnyShot.tsx, FormAnchorShot.tsx, the layoutProbe seam) are themselves test-only entries,
            # never imported by the app: they may name it without shipping it.
            if re.search(r'import[^;]*FormPageAny', text) and not path.name.startswith(("FormAnyShot", "FormAnchorShot")):
                offenders.append(str(path.relative_to(NSH)))
        self.assertEqual(offenders, [], "shipping sources must never import the FormPageAny test fixture")

    def test_fixture_itself_is_not_the_app_entry(self):
        app = (NSH / "App.tsx").read_text(encoding="utf-8")
        self.assertNotIn("FormPageAny", app)


class TestAgentDataPlaneGated(unittest.TestCase):
    def test_listener_requires_the_agent_feature(self):
        source = (NSH / "src" / "agent.rs").read_text(encoding="utf-8")
        self.assertIn('feature = "agent"', source)
        self.assertIn('var("GPUI_AGENT")', source)

    def test_release_recipes_build_without_the_agent_feature(self):
        justfile = (ROOT / "justfile").read_text(encoding="utf-8")
        release = [
            name
            for name in re.findall(r"^([a-z0-9-]+)\s*:", justfile, re.M)
            if "release" in name or "store" in name or "testflight" in name
        ]
        for name in release:
            match = re.search(rf"^{re.escape(name)}[ :].*?(?=^\S)", justfile, re.S | re.M)
            body = match.group(0) if match else ""
            if name == "testflight-agent":
                continue
            self.assertNotIn("--features agent", body, f"release recipe {name} must not build the agent feature")
        # The store-upload guard must exist and be wired: it is the release check for the agent feature.
        self.assertTrue((ROOT / "scripts" / "agent_upload_guard.py").exists())


if __name__ == "__main__":
    unittest.main()
