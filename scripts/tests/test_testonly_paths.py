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
            if re.search(r'(import[^;]*\bFormPageAny\b|export[^;]*\bfrom\b[^;]*FormPageAny|import\s*\([^)]*FormPageAny|require\s*\([^)]*FormPageAny)', text):
                offenders.append(str(path.relative_to(NSH)))
        self.assertEqual(offenders, [], "shipping sources must never import the FormPageAny test fixture")

    def test_app_import_graph_never_reaches_the_fixture_entries(self):
        # The proof the name exemption used to assert: walk every relative import/export from nsh/App.tsx and
        # confirm none of the test-only fixture entries (FormPageAny, FormAnyShot, FormAnchorShot) is reachable.
        fixtures = {"FormPageAny", "FormAnyShot", "FormAnchorShot"}
        seen = set()
        todo = [NSH / "App.tsx"]
        edge = re.compile(r'(?:import|export)[^;]*?\bfrom\b\s*["\']([^"\']+)["\']|import\s*\(\s*["\']([^"\']+)["\']|require\s*\(\s*["\']([^"\']+)["\']')
        while todo:
            current = todo.pop()
            if current in seen or not current.exists() or not current.is_file():
                continue
            seen.add(current)
            text = current.read_text(encoding="utf-8", errors="replace")
            for hit in edge.finditer(text):
                spec = next((group for group in hit.groups() if group), None)
                if not spec or not spec.startswith("."):
                    continue
                base = (current.parent / spec).resolve()
                candidates = [base] + [base.with_suffix(suffix) for suffix in (".ts", ".tsx", ".d.ts")] + [base / "index.ts", base / "index.tsx"]
                for candidate in candidates:
                    if candidate.exists():
                        if any(candidate.name.startswith(name) for name in fixtures):
                            self.fail(f"the app's import graph reaches the test-only fixture {candidate.relative_to(NSH)} through {current.relative_to(NSH)}")
                        todo.append(candidate)
                        break

    def test_fixture_itself_is_not_the_app_entry(self):
        app = (NSH / "App.tsx").read_text(encoding="utf-8")
        self.assertNotIn("FormPageAny", app)

    def test_agent_upload_guard_refuses_an_agent_marked_artifact(self):
        # The release check itself, run as the check: a built artifact carrying the agent's marker is refused.
        import plistlib
        import subprocess
        import sys
        import tempfile
        sys.path.insert(0, str(ROOT / "scripts"))
        import agent_upload_guard as guard
        with tempfile.TemporaryDirectory() as tmp:
            app = Path(tmp) / "Proof.app"
            app.mkdir()
            (app / "Info.plist").write_bytes(plistlib.dumps({"CFBundleExecutable": "proof"}))
            (app / "proof").write_bytes(b"plain-binary" + guard.AGENT_MARKER + b"tail")
            run = subprocess.run(
                [sys.executable, str(ROOT / "scripts" / "agent_upload_guard.py"), "check", "ios", str(app)],
                capture_output=True, text=True)
            self.assertEqual(run.returncode, 1, f"an agent-marked artifact must be refused: {run.stderr}")
            self.assertIn("agent build", run.stderr)
            # And the control: a clean binary of the same shape passes, so the refusal above is the marker's doing.
            (app / "proof").write_bytes(b"plain-binary-tail")
            clean = subprocess.run(
                [sys.executable, str(ROOT / "scripts" / "agent_upload_guard.py"), "check", "ios", str(app)],
                capture_output=True, text=True)
            self.assertEqual(clean.returncode, 0, f"a clean artifact must pass: {clean.stderr}")

    def test_agent_upload_guard_refuses_agent_provenance(self):
        import plistlib
        import subprocess
        import sys
        import tempfile
        sys.path.insert(0, str(ROOT / "scripts"))
        import agent_upload_guard as guard
        with tempfile.TemporaryDirectory() as tmp:
            app = Path(tmp) / "Proof.app"
            app.mkdir()
            (app / "Info.plist").write_bytes(plistlib.dumps({"CFBundleExecutable": "proof"}))
            (app / "proof").write_bytes(b"plain-binary-tail")
            provenance = Path(tmp) / "proof.provenance.txt"
            provenance.write_text("build=123\nagent=1\n", encoding="utf-8")
            run = subprocess.run(
                [sys.executable, str(ROOT / "scripts" / "agent_upload_guard.py"), "check", "ios", str(app),
                 "--provenance", str(provenance)],
                capture_output=True, text=True)
            self.assertEqual(run.returncode, 1, f"agent=1 provenance must be refused: {run.stderr}")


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
        feature_shapes = ("--features agent", "--features=agent", "--all-features", "FEATURES=agent", "features agent")
        for name in release:
            match = re.search(rf"^{re.escape(name)}[ :].*?(?=^\S)", justfile, re.S | re.M)
            body = match.group(0) if match else ""
            carries_agent = any(shape in body for shape in feature_shapes) or " --agent" in body or "--agent " in body
            if not carries_agent:
                continue
            # A recipe may carry the agent feature only when its artifact's destination is the guarded internal
            # TestFlight path, never the store's review path: it must upload through `testflight-upload yes`, the
            # one invocation that passes allow-agent into scripts/agent_upload_guard.py. The recipe's name is
            # irrelevant — a renamed or new agent recipe is held to the same shape, and one whose destination is
            # not the guarded non-review upload fails here.
            self.assertIn(
                "testflight-upload yes", body,
                f"release recipe {name} carries the agent feature without the guarded internal-TestFlight "
                "destination (testflight-upload yes): the agent feature must never reach the store's review path")
        # The store-upload guard must exist and be wired: it is the release check for the agent feature.
        self.assertTrue((ROOT / "scripts" / "agent_upload_guard.py").exists())


if __name__ == "__main__":
    unittest.main()
