import os
from pathlib import Path
import shutil
import subprocess
import unittest


ROOT = Path(__file__).resolve().parents[2]
SCRIPT_PATH = ROOT / "scripts/setup-windows-printer-matrix.ps1"
WORKFLOW_PATH = ROOT / ".github/workflows/windows-print-proof.yml"
SCRIPT = SCRIPT_PATH.read_text(encoding="utf-8")
WORKFLOW = WORKFLOW_PATH.read_text(encoding="utf-8")


class WindowsPrinterMatrixScriptTests(unittest.TestCase):
    def test_installs_the_three_printer_matrix_entries(self):
        self.assertIn("Enable-PrintFeature 'Printing-PrintToPDFServices-Features'", SCRIPT)
        self.assertIn("Enable-PrintFeature 'Printing-XPSServices-Features'", SCRIPT)
        self.assertIn("Ensure-Printer 'Microsoft Print to PDF' 'Microsoft Print To PDF' 'PORTPROMPT:'", SCRIPT)
        self.assertIn(
            "Ensure-Printer 'Microsoft XPS Document Writer' 'Microsoft XPS Document Writer v4' 'PORTPROMPT:'",
            SCRIPT,
        )
        self.assertIn("Ensure-Printer $PostScriptPrinterName 'Microsoft PS Class Driver' 'FILE:' $true", SCRIPT)
        self.assertIn("[string]$PostScriptPrinterName = 'eBIRForms PostScript FILE'", SCRIPT)

    def test_starts_spooler_and_installs_pinned_ghostscript_without_a_machine_path(self):
        self.assertIn("Set-Service -Name Spooler -StartupType Automatic", SCRIPT)
        self.assertIn("Start-Service -Name Spooler", SCRIPT)
        self.assertIn("$GhostscriptVersion = '10.8.1'", SCRIPT)
        self.assertIn("choco.exe install ghostscript --version=$GhostscriptVersion -y --no-progress", SCRIPT)
        self.assertIn("[Environment]::GetEnvironmentVariable('Path', 'Machine')", SCRIPT)
        self.assertIn("$env:Path = \"$env:Path;$entry\"", SCRIPT)
        self.assertIn("throw 'Ghostscript is missing and Chocolatey is not available'", SCRIPT)
        self.assertIn("Test-PinnedGhostscript $ghostscript", SCRIPT)
        self.assertIn("Test-Ghostscript $ghostscript", SCRIPT)
        self.assertNotIn("C:\\Users", SCRIPT)
        self.assertNotIn("devinbox", SCRIPT.lower())

    def test_letter_region_is_explicitly_verified_not_assumed(self):
        self.assertIn("[switch]$RequireLetterRegion", SCRIPT)
        self.assertIn("[switch]$SetLetterRegion", SCRIPT)
        self.assertIn("HKCU:\\Control Panel\\International", SCRIPT)
        self.assertIn("$culture -eq 'en-US' -and $geoId -eq 244", SCRIPT)
        self.assertIn("A Letter-default region is required", SCRIPT)

    def test_public_setup_text_carries_no_secret_or_identity(self):
        forbidden = ("GH_EBIRFORMS_PAT", "support@", "C:\\Users\\Administrator", "C:\\Users\\")
        for text in (SCRIPT, WORKFLOW):
            for needle in forbidden:
                self.assertNotIn(needle, text)

    @unittest.skipUnless(os.name == "nt" and shutil.which("powershell"), "Windows PowerShell required")
    def test_powershell_syntax_parses(self):
        command = (
            "$tokens=$null; $errors=$null; "
            f"[void][System.Management.Automation.Language.Parser]::ParseFile('{SCRIPT_PATH}',[ref]$tokens,[ref]$errors); "
            "if ($errors.Count) { $errors | ForEach-Object { [Console]::Error.WriteLine($_.Message) }; exit 1 }"
        )
        result = subprocess.run(
            ["powershell", "-NoProfile", "-NonInteractive", "-Command", command],
            text=True,
            capture_output=True,
        )
        self.assertEqual(result.returncode, 0, result.stderr)


class WindowsPrintProofWorkflowTests(unittest.TestCase):
    def test_label_gated_no_gpu_job_runs_lane_d_print_to_proof_once(self):
        self.assertIn("workflow_dispatch:", WORKFLOW)
        self.assertIn("pull_request:", WORKFLOW)
        self.assertIn("types: [labeled, synchronize]", WORKFLOW)
        self.assertIn('default: "html-removal/d-windows-print"', WORKFLOW)
        self.assertIn("runs-on: windows-2025", WORKFLOW)
        self.assertIn("timeout-minutes: 60", WORKFLOW)
        self.assertIn("contains(github.event.pull_request.labels.*.name, 'ci:windows-print')", WORKFLOW)
        self.assertIn("the PR changes nsh/src/print*", WORKFLOW)
        self.assertIn("$_ -like 'nsh/src/print*'", WORKFLOW)
        self.assertIn("ref: ${{ steps.lane.outputs.lane_ref }}", WORKFLOW)
        self.assertIn("print_to spooler proof, no GPU", WORKFLOW)
        self.assertIn(
            "cargo test --manifest-path nsh/Cargo.toml --lib "
            "print::windows::tests::virtual_printers_accept_one_banded_a4_page -- --ignored --exact --nocapture",
            WORKFLOW,
        )
        self.assertIn("(?m)^running 1 test\\r?$", WORKFLOW)
        self.assertIn("test result: ok\\. 1 passed;", WORKFLOW)

    def test_workflow_repeats_machine_setup_and_pins_the_nsh_checkout(self):
        self.assertIn("setup-windows-printer-matrix.ps1 -RequireLetterRegion", WORKFLOW)
        self.assertIn("./buwiz-forms/.github/actions/kit-pins", WORKFLOW)
        self.assertIn("repository: ${{ steps.kit-pins.outputs.kit_repository }}", WORKFLOW)
        self.assertIn("ref: ${{ steps.kit-pins.outputs.kit_ref }}", WORKFLOW)
        self.assertIn("uses: ./buwiz-forms/.github/actions/cargo", WORKFLOW)

    def test_workflow_is_read_only_and_uses_no_secret_values(self):
        self.assertIn("permissions:\n  contents: read\n  pull-requests: read", WORKFLOW)
        self.assertNotIn("secrets.", WORKFLOW)


if __name__ == "__main__":
    unittest.main()
