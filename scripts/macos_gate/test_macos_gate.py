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

    def test_extract_machine_placement_and_fail_closed_on_missing_spread_or_bounds(self):
        with self.assertRaises(RuntimeError):
            render_pdfium.extract_machine_placement({"pages": []})

        with self.assertRaises(RuntimeError):
            render_pdfium.extract_machine_placement(
                {"pages": [{"pdfkit_x_pt": 0.125, "pdfkit_top_gap_pt": -11.25}, {"stem": "2551q"}]}
            )

        ok = {
            "pages": [
                {"pdfkit_x_pt": 0.125, "pdfkit_top_gap_pt": -11.25},
                {"pdfkit_x_pt": 0.130, "pdfkit_top_gap_pt": -11.24},
            ]
        }
        self.assertEqual(render_pdfium.extract_machine_placement(ok), (0.125, -11.25))

        # Min-to-max spread of 0.08 pt (> 0.05 pt) must fail even when each is within 0.04 pt of coords[0].
        spread_bad = {
            "pages": [
                {"pdfkit_x_pt": 0.125, "pdfkit_top_gap_pt": -11.25},
                {"pdfkit_x_pt": 0.125, "pdfkit_top_gap_pt": -11.29},
                {"pdfkit_x_pt": 0.125, "pdfkit_top_gap_pt": -11.21},
            ]
        }
        with self.assertRaises(RuntimeError):
            render_pdfium.extract_machine_placement(spread_bad)

        # Out-of-bounds probe offset (e.g. 50 pt regression) must fail closed.
        bounds_bad = {
            "pages": [
                {"pdfkit_x_pt": 0.125, "pdfkit_top_gap_pt": -50.0},
            ]
        }
        with self.assertRaises(RuntimeError):
            render_pdfium.extract_machine_placement(bounds_bad)

    def test_align_pdfkit_bitmap_undoes_macos_generic_printer_offset_and_quartz_width(self):
        # Simulate macos-15 Generic Printer output: x_pt=+0.125 (+1 px at 600 dpi),
        # top_gap_pt=-11.25 (-94 px at 600 dpi), and 2 px narrower Quartz width.
        native = np.full((400, 200, 3), 255, dtype=np.uint8)
        native[200:220, 80:120, :] = 0

        pdfkit = np.full((400, 198, 3), 255, dtype=np.uint8)
        # Shifted right by +1 px and UP by -94 px relative to native
        pdfkit[106:126, 81:121, :] = 0

        aligned = render_pdfium.align_pdfkit_bitmap(
            pdfkit, x_pt=0.125, top_gap_pt=-11.25, target_w=200, target_h=400, dpi=600.0
        )
        self.assertEqual(aligned.shape, native.shape)
        self.assertTrue(np.array_equal(aligned, native))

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
