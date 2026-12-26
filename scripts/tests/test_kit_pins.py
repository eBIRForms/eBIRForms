import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
import kit_pins


class KitPinsTests(unittest.TestCase):
    def test_the_one_file_has_todays_exact_values(self):
        self.assertEqual(kit_pins.read_pins(), {
            "kit_repository": "hexuria/nsh",
            "kit_branch": "line/0.11.1",
            "kit_version": "0.11.1",
            "kit_ref": "9e92915b5e623be77ce2749d9cc1a842787c47ba",
            "plug_repository": "hexuria/nsh-gpui-agent",
            "plug_ref": "2c7c3bcfc84d83d2903d245816ed919e872ae1d4",
            "gpui_agent_version": "0.5.0",
        })

    def test_cargo_manifests_and_the_cli_install_pin_agree(self):
        self.assertEqual(kit_pins.check_cargo(kit_pins.read_pins()), [])

    def test_workflows_read_the_one_file_and_name_no_commit(self):
        pins = kit_pins.read_pins()
        workflows = list((ROOT / ".github/workflows").glob("*.yml"))
        self.assertTrue(workflows)
        for workflow in workflows:
            text = workflow.read_text(encoding="utf-8")
            self.assertNotIn(pins["kit_ref"], text, workflow.name)
            self.assertNotIn(pins["plug_ref"], text, workflow.name)
            self.assertNotIn("NSH_PINNED_REF:", text, workflow.name)
        for name in ("ci.yml", "nsh.yml", "release-linux.yml", "release-macos.yml", "release-windows.yml", "release.yml"):
            self.assertIn("actions/kit-pins", (ROOT / ".github/workflows" / name).read_text(encoding="utf-8"), name)

    def test_the_cli_prints_shell_and_github_output_from_the_one_file(self):
        for argument, first in (("env", "NSH_REPOSITORY=hexuria/nsh"), ("output", "kit_repository=hexuria/nsh")):
            result = subprocess.run([sys.executable, str(ROOT / "scripts/kit_pins.py"), argument], text=True, capture_output=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout.splitlines()[0], first)
            self.assertIn("9e92915b5e623be77ce2749d9cc1a842787c47ba", result.stdout)


    def test_live_docs_name_no_different_kit_or_plug_commit(self):
        pins = kit_pins.read_pins()
        scan_roots = [ROOT / "docs", ROOT / "crew", ROOT / ".devin", ROOT / ".claude", ROOT / "AGENTS.md", ROOT / "README.md", ROOT / "nsh/AGENTS.md"]
        files = []
        for root in scan_roots:
            if root.is_dir():
                files.extend(path for path in root.rglob("*") if path.is_file() and "proof" not in path.parts and path.suffix not in {".png", ".jpg", ".pdf", ".zip"})
            elif root.exists():
                files.append(root)
        for path in files:
            try:
                lines = path.read_text(encoding="utf-8").splitlines()
            except UnicodeDecodeError:
                continue
            for number, line in enumerate(lines, 1):
                if "c47f05ef" in line or "365adda2" in line:
                    self.assertTrue(pins["kit_ref"] in line or pins["plug_ref"] in line, f"{path}:{number}")

    def test_nsh_check_guards_the_installed_cli_against_the_pin(self):
        justfile = (ROOT / "justfile").read_text(encoding="utf-8")
        self.assertEqual(justfile.count("check_nsh_cli_pin.py"), 2)
        script = (ROOT / "scripts/check_nsh_cli_pin.py").read_text(encoding="utf-8")
        self.assertIn('"--version"', script)
        self.assertIn('pin.startswith(match.group(1))', script)

if __name__ == "__main__":
    unittest.main()
