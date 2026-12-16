import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
MACOS_GATE_DIR = Path(__file__).resolve().parent
WINDOWS_GATE_DIR = ROOT / "scripts" / "windows_gate"
COMPARE_SCRIPT = WINDOWS_GATE_DIR / "compare_gate.py"

sys.path.insert(0, str(MACOS_GATE_DIR))
sys.path.insert(0, str(WINDOWS_GATE_DIR))

import render_pdfium  # noqa: E402
import run_macos_gate  # noqa: E402
import run_windows_gate  # noqa: E402


def write_image(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    Image.new("RGB", (32, 32), (value, value, value)).save(path)


class MacosGateTests(unittest.TestCase):
    def test_in_tree_corpus_matches_shared_pin(self):
        inputs = ROOT / "crates" / "bir-app-api" / "tests" / "v2-print-input"
        blank, filled, errors = run_windows_gate.check_corpus(ROOT, inputs)
        self.assertEqual(errors, [])
        self.assertEqual(len(blank), 44)
        self.assertEqual(len(filled), 80)

    def test_check_page_a4_pt_accepts_portrait_landscape_and_quartz_rounding(self):
        self.assertTrue(render_pdfium.check_page_a4_pt(595.28, 841.89))
        self.assertTrue(render_pdfium.check_page_a4_pt(595.0, 842.0))
        self.assertTrue(render_pdfium.check_page_a4_pt(841.89, 595.28))
        self.assertFalse(render_pdfium.check_page_a4_pt(612.0, 792.0))
        self.assertFalse(render_pdfium.check_page_a4_pt(595.28, 830.0))

    def test_downsample4_averages_exact_4x4_blocks(self):
        rgb = np.zeros((8, 8, 3), dtype=np.uint8)
        rgb[:4, :4, :] = 160
        rgb[4:, 4:, :] = 80
        small = render_pdfium.downsample4(rgb)
        self.assertEqual(small.shape, (2, 2, 3))
        self.assertTrue(np.all(small[0, 0] == 160))
        self.assertTrue(np.all(small[0, 1] == 0))
        self.assertTrue(np.all(small[1, 1] == 80))

    def test_resolve_pdfium_library_prefers_pdfium_lib_then_dll(self):
        self.assertEqual(
            render_pdfium.resolve_pdfium_library(
                {"PDFIUM_LIB": "/opt/libpdfium.dylib", "PDFIUM_DLL": "C:\\pdfium.dll"}
            ),
            "/opt/libpdfium.dylib",
        )
        self.assertEqual(
            render_pdfium.resolve_pdfium_library({"PDFIUM_DLL": "C:\\pdfium.dll"}),
            "C:\\pdfium.dll",
        )
        self.assertEqual(render_pdfium.resolve_pdfium_library({}), "")

    def test_shard_plan_and_binary_path_resolution(self):
        plan = run_macos_gate.build_shard_plan(
            ["a", "b", "c", "d", "e"], jobs=3, run_id="r1", started=100.0
        )
        self.assertEqual(plan["run_id"], "r1")
        self.assertEqual(plan["shards"], {"0": ["a", "d"], "1": ["b", "e"], "2": ["c"]})

        default_bin = run_macos_gate.resolve_harness_binary(Path("/repo"), env={})
        self.assertIn("nsh", default_bin.parts)
        self.assertEqual(default_bin.stem, "macos-print-gate")

        override_bin = run_macos_gate.resolve_harness_binary(
            Path("/repo"), env={"CARGO_TARGET_DIR": "/custom-target"}
        )
        self.assertEqual(override_bin.parent, Path("/custom-target/debug"))

    def test_compare_gate_writes_macos_prefixed_reports_and_fails_closed(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            for folder in ("raster150", "pdfium150"):
                (base / folder).mkdir()
            write_image(base / "raster150" / "2551q-page-01.png", 255)
            write_image(base / "pdfium150" / "2551q-page-01.png", 255)
            (base / "windows-gate-manifest.json").write_text(
                json.dumps(
                    {
                        "samples": [
                            {
                                "stem": "2551q",
                                "slug": "2551q",
                                "kind": "blank",
                                "pages": 1,
                                "error": None,
                                "pdf_bytes_equal": True,
                                "pdf_sha256": "a",
                                "pdf_repeat_sha256": "a",
                            }
                        ],
                        "pages": [
                            {"stem": "2551q", "page": 1, "file": "2551q-page-01.png"}
                        ],
                    }
                ),
                encoding="utf-8",
            )
            (base / "pdfium150-manifest.json").write_text(
                json.dumps({"errors": []}), encoding="utf-8"
            )
            expected = base / "macos-gate-expected.json"
            expected.write_text(json.dumps({"stems": ["2551q"]}), encoding="utf-8")

            ok = subprocess.run(
                [
                    sys.executable,
                    str(COMPARE_SCRIPT),
                    str(base),
                    "--expect",
                    str(expected),
                    "--prefix",
                    "macos-gate",
                    "--title",
                    "macOS native print gate report",
                ],
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
            )
            self.assertEqual(ok.returncode, 0, ok.stderr + ok.stdout)
            report_json = base / "macos-gate-report.json"
            report_md = base / "macos-gate-report.md"
            self.assertTrue(report_json.exists())
            self.assertTrue(report_md.exists())
            self.assertIn("# macOS native print gate report", report_md.read_text(encoding="utf-8"))
            self.assertEqual(json.loads(report_json.read_text(encoding="utf-8"))["fail_closed_errors"], [])

            # Mutate expected corpus -> must fail closed.
            expected.write_text(json.dumps({"stems": ["2551q", "missing"]}), encoding="utf-8")
            bad = subprocess.run(
                [
                    sys.executable,
                    str(COMPARE_SCRIPT),
                    str(base),
                    "--expect",
                    str(expected),
                    "--prefix",
                    "macos-gate",
                    "--title",
                    "macOS native print gate report",
                ],
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
            )
            self.assertNotEqual(bad.returncode, 0)
            self.assertIn("macos-gate fail-closed", bad.stderr)


if __name__ == "__main__":
    unittest.main()
