"""The Microsoft Store MSIX packaging path refuses an agent-enabled binary.

The marker is gpui-agent's hello feature list (`snapshot_compact`), the same artifact signal the macOS and iOS upload
guards use. On Windows the test uses a real system executable renamed to `eBIRForms.exe`: the clean case therefore goes
through the real MSIX packaging script, while a planted marker must stop that script before a package exists.
"""

import os
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))

from agent_upload_guard import AGENT_MARKER  # noqa: E402

PACKAGE_MSIX = ROOT / "scripts/package_msix.ps1"
AUDIT = ROOT / "scripts/audit_msix_no_agent.py"
WINDOWS = os.name == "nt"


def powershell() -> str:
    return "powershell.exe"


def make_payload(folder: Path, *, agent: bool) -> Path:
    payload = folder / "payload"
    (payload / "nsh").mkdir(parents=True)
    (payload / "print-overrides").mkdir()
    system_root = Path(os.environ.get("SystemRoot", r"C:\Windows"))
    executable = (system_root / "System32" / "notepad.exe").read_bytes()
    if agent:
        executable += b"\x00" + AGENT_MARKER + b"\x00"
    (payload / "eBIRForms.exe").write_bytes(executable)
    (payload / "nsh" / "bundle.nshc").write_bytes(b"test bundle")
    (payload / "nsh" / "app.json").write_text('{"name":"test"}', encoding="utf-8")
    (payload / "print-overrides" / "test.css").write_text("body {}", encoding="utf-8")
    (payload / "ebirforms-no-self-update").write_bytes(b"")
    return payload


def run_msix_package(payload: Path, out_file: Path) -> subprocess.CompletedProcess:
    command = [
        powershell(),
        "-NoProfile",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
        str(PACKAGE_MSIX),
        "-ExePath",
        str(payload / "eBIRForms.exe"),
        "-AssetsDir",
        str(ROOT / "assets"),
        "-NshPayload",
        str(payload),
        "-Version",
        "0.2.1",
        "-BuildNumber",
        "1",
        "-OutFile",
        str(out_file),
    ]
    return subprocess.run(command, capture_output=True, timeout=180)


class AuditScriptTests(unittest.TestCase):
    def run_audit(self, package_root: Path) -> subprocess.CompletedProcess:
        return subprocess.run(
            [sys.executable, str(AUDIT), "--package-root", str(package_root)],
            capture_output=True,
            text=True,
        )

    def test_a_planted_agent_marker_fails(self):
        with tempfile.TemporaryDirectory() as tmp:
            package_root = Path(tmp) / "package"
            package_root.mkdir()
            (package_root / "eBIRForms.exe").write_bytes(b"plain prefix\x00" + AGENT_MARKER + b"\x00suffix")
            result = self.run_audit(package_root)
            self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
            self.assertIn("snapshot_compact", result.stderr)
            self.assertIn("eBIRForms.exe", result.stderr)

    def test_a_clean_binary_passes(self):
        with tempfile.TemporaryDirectory() as tmp:
            package_root = Path(tmp) / "package"
            package_root.mkdir()
            (package_root / "eBIRForms.exe").write_bytes(b"plain binary without the driver marker")
            result = self.run_audit(package_root)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_the_packaging_script_runs_the_audit_before_building_the_msix(self):
        script = PACKAGE_MSIX.read_text(encoding="utf-8")
        self.assertIn("audit_msix_no_agent.py", script)
        self.assertLess(script.index("audit_msix_no_agent.py"), script.index("$vswhere ="))


@unittest.skipUnless(WINDOWS, "exercises the real Windows MSIX packaging script")
class WindowsPackagingTests(unittest.TestCase):
    def test_a_planted_agent_marker_fails_packaging_before_an_msix_exists(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            payload = make_payload(folder, agent=True)
            out_file = folder / "out" / "eBIRForms.msix"
            result = run_msix_package(payload, out_file)
            output = result.stdout.decode(errors="replace") + result.stderr.decode(errors="replace")
            self.assertNotEqual(result.returncode, 0, output)
            self.assertIn("snapshot_compact", output)
            self.assertFalse(out_file.exists(), output)

    def test_a_clean_binary_passes_packaging(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            payload = make_payload(folder, agent=False)
            out_file = folder / "out" / "eBIRForms.msix"
            result = run_msix_package(payload, out_file)
            output = result.stdout.decode(errors="replace") + result.stderr.decode(errors="replace")
            self.assertEqual(result.returncode, 0, output)
            self.assertTrue(out_file.is_file())
            with zipfile.ZipFile(out_file) as package:
                executable = package.read("eBIRForms.exe")
            self.assertNotIn(AGENT_MARKER, executable)


if __name__ == "__main__":
    unittest.main()
