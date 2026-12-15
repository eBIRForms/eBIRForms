import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
SCRIPT_PATH = ROOT / "scripts/compare_native_pdf_baseline.py"
CI_WORKFLOW_PATH = ROOT / ".github/workflows/ci.yml"
SCRIPT = SCRIPT_PATH.read_text(encoding="utf-8")
CI_WORKFLOW = CI_WORKFLOW_PATH.read_text(encoding="utf-8")

try:
    from PIL import Image

    sys.path.insert(0, str(ROOT))
    import scripts.compare_native_pdf_baseline as compare_native

    IMPORT_ERROR = None
except Exception as error:  # pragma: no cover - depends on the runner's Python imaging packages
    Image = None
    compare_native = None
    IMPORT_ERROR = error


class NativePdfCompareStaticTests(unittest.TestCase):
    def test_command_covers_manifest_rendering_reports_and_threshold(self):
        for needle in (
            "--baseline-manifest",
            "--baseline-rasters",
            "--native-pdfs",
            "--json-report",
            "--markdown-report",
            '"-r150"',
            "-sDEVICE=png16m",
            "wrong-page",
            "wrong-form",
            "OVER16_MAX = 0.08",
            "MEAN_DIFF_MAX = 12.0",
            "SHIFT_LIMIT = 3",
            "GHOSTSCRIPT_TIMEOUT_SECONDS",
            "timeout=GHOSTSCRIPT_TIMEOUT_SECONDS",
        ):
            self.assertIn(needle, SCRIPT)

    def test_public_script_carries_no_machine_path_or_secret(self):
        for needle in ("C:\\Users", "devinbox", "GH_EBIRFORMS_PAT", "support@"):
            self.assertNotIn(needle, SCRIPT)

    def test_ci_script_lanes_install_the_comparison_dependencies(self):
        self.assertEqual(
            CI_WORKFLOW.count("python -m pip install --disable-pip-version-check numpy==2.2.6 Pillow==11.3.0"),
            3,
        )


@unittest.skipIf(compare_native is None, "Pillow/numpy comparison dependencies are unavailable")
class NativePdfCompareImageTests(unittest.TestCase):
    def write_png(self, path, box=None, size=(64, 64)):
        image = Image.new("RGB", size, "white")
        if box is not None:
            for y in range(box[1], box[3]):
                for x in range(box[0], box[2]):
                    image.putpixel((x, y), (0, 0, 0))
        image.save(path)

    def test_identical_images_pass_and_different_images_fail(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            ref = folder / "ref.png"
            same = folder / "same.png"
            different = folder / "different.png"
            self.write_png(ref, (5, 5, 25, 25))
            shutil.copy(ref, same)
            self.write_png(different, (35, 35, 55, 55))

            passed = compare_native.compare_images(ref, same)
            self.assertTrue(passed["passes"])
            self.assertEqual(passed["metrics"]["mean_diff"], 0.0)

            failed = compare_native.compare_images(ref, different)
            self.assertFalse(failed["passes"])
            self.assertGreater(failed["metrics"]["mean_diff"], compare_native.MEAN_DIFF_MAX)
            self.assertGreater(failed["metrics"]["over16"], compare_native.OVER16_MAX)

    def test_a_three_pixel_shift_is_refined_to_exact_alignment(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            ref = folder / "ref.png"
            shifted = folder / "shifted.png"
            self.write_png(ref, (100, 100, 300, 300), size=(1240, 1754))
            self.write_png(shifted, (103, 103, 303, 303), size=(1240, 1754))

            result = compare_native.compare_images(ref, shifted)
            self.assertTrue(result["passes"])
            self.assertEqual(result["metrics"]["dx"], 3)
            self.assertEqual(result["metrics"]["dy"], 3)
            self.assertEqual(result["metrics"]["mean_diff"], 0.0)
            self.assertEqual(result["metrics"]["over16"], 0.0)

    def test_a_four_pixel_shift_is_not_clamped_into_a_pass(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            ref = folder / "ref.png"
            shifted = folder / "shifted.png"
            self.write_png(ref, (100, 100, 300, 300), size=(1240, 1754))
            self.write_png(shifted, (104, 104, 304, 304), size=(1240, 1754))

            result = compare_native.compare_images(ref, shifted)
            self.assertFalse(result["passes"])
            self.assertEqual(result["metrics"]["dx"], 4)
            self.assertEqual(result["metrics"]["dy"], 4)
            self.assertEqual(result["metrics"]["mean_diff"], 0.0)
            self.assertEqual(result["metrics"]["over16"], 0.0)

    def test_negative_control_uses_the_most_similar_wrong_candidate(self):
        candidates = [
            {"metrics": {"mean_diff": 50.0, "over16": 0.9}},
            {"metrics": {"mean_diff": 1.0, "over16": 0.01}},
            {"metrics": {"mean_diff": 20.0, "over16": 0.4}},
        ]
        self.assertIs(compare_native.stronger_control(candidates), candidates[1])

    def test_ghostscript_timeout_is_returned_as_a_render_failure(self):
        with tempfile.TemporaryDirectory() as folder:
            with mock.patch.object(
                compare_native.subprocess,
                "run",
                side_effect=subprocess.TimeoutExpired(["gs"], compare_native.GHOSTSCRIPT_TIMEOUT_SECONDS),
            ):
                render = compare_native.render_pdf("gs", "input.pdf", Path(folder))
            self.assertEqual(render["returncode"], 124)
            self.assertIn("timed out", render["stderr"])
            self.assertEqual(render["pages"], [])


@unittest.skipIf(compare_native is None, "Pillow/numpy comparison dependencies are unavailable")
class NativePdfCompareCommandTests(unittest.TestCase):
    def write_png(self, path, box):
        image = Image.new("RGB", (64, 64), "white")
        for y in range(box[1], box[3]):
            for x in range(box[0], box[2]):
                image.putpixel((x, y), (0, 0, 0))
        image.save(path)

    def make_fixture(self, root):
        root = Path(root)
        rasters = root / "rasters"
        pdfs = root / "pdfs"
        outputs = root / "outputs"
        for directory in (rasters, pdfs, outputs):
            directory.mkdir(parents=True)

        boxes = {
            "sample-a-page-01.png": (5, 5, 25, 25),
            "sample-a-page-02.png": (35, 5, 55, 25),
            "sample-b-page-01.png": (5, 35, 25, 55),
        }
        for name, box in boxes.items():
            self.write_png(rasters / name, box)
            self.write_png(outputs / name, box)

        manifest = {
            "results": [
                {
                    "stem": "sample-a",
                    "slug": "form-a",
                    "rasters": [
                        {"file": "sample-a-page-01.png"},
                        {"file": "sample-a-page-02.png"},
                    ],
                },
                {
                    "stem": "sample-b",
                    "slug": "form-b",
                    "rasters": [{"file": "sample-b-page-01.png"}],
                },
            ]
        }
        manifest_path = root / "baseline.json"
        manifest_path.write_text(json.dumps(manifest), encoding="utf-8")
        (pdfs / "sample-a.pdf").write_bytes(b"pdf")
        (pdfs / "sample-b.pdf").write_bytes(b"pdf")
        return manifest_path, rasters, pdfs, outputs

    def fake_render(self, _ghostscript, source, target_dir):
        source = Path(source)
        target_dir = Path(target_dir)
        target_dir.mkdir(parents=True, exist_ok=True)
        fixture_outputs = source.parent.parent / "outputs"
        pages = sorted(fixture_outputs.glob(f"{source.stem}-page-*.png"))
        copied = []
        for index, page in enumerate(pages, start=1):
            target = target_dir / f"page-{index:02d}.png"
            shutil.copy(page, target)
            copied.append(target)
        return {"returncode": 0, "stdout": "", "stderr": "", "pages": copied}

    def test_one_command_emits_json_markdown_and_negative_controls(self):
        with tempfile.TemporaryDirectory() as folder:
            manifest, rasters, pdfs, _outputs = self.make_fixture(folder)
            json_report = Path(folder) / "report.json"
            markdown_report = Path(folder) / "report.md"
            with mock.patch.object(compare_native, "render_pdf", side_effect=self.fake_render):
                code = compare_native.main(
                    [
                        "--baseline-manifest",
                        str(manifest),
                        "--baseline-rasters",
                        str(rasters),
                        "--native-pdfs",
                        str(pdfs),
                        "--ghostscript",
                        "ghostscript-unused-in-test",
                        "--work-dir",
                        str(Path(folder) / "work"),
                        "--json-report",
                        str(json_report),
                        "--markdown-report",
                        str(markdown_report),
                    ]
                )
            self.assertEqual(code, 0)
            report = json.loads(json_report.read_text(encoding="utf-8"))
            self.assertTrue(report["summary"]["pass"])
            self.assertEqual(report["summary"]["samples_passed"], 2)
            self.assertEqual(report["summary"]["pages_passed"], 3)
            self.assertEqual(report["summary"]["wrong_page_controls"], 1)
            self.assertEqual(report["summary"]["wrong_page_controls_rejected"], 1)
            self.assertEqual(report["summary"]["wrong_form_controls"], 2)
            self.assertEqual(report["summary"]["wrong_form_controls_rejected"], 2)
            markdown = markdown_report.read_text(encoding="utf-8")
            self.assertIn("Overall: PASS", markdown)
            self.assertIn("wrong-page", SCRIPT)
            self.assertIn("| sample-a | 2/2 | 2 |", markdown)

    def test_missing_native_pdf_fails_the_command(self):
        with tempfile.TemporaryDirectory() as folder:
            manifest, rasters, pdfs, _outputs = self.make_fixture(folder)
            (pdfs / "sample-b.pdf").unlink()
            with mock.patch.object(compare_native, "render_pdf", side_effect=self.fake_render):
                code = compare_native.main(
                    [
                        "--baseline-manifest",
                        str(manifest),
                        "--baseline-rasters",
                        str(rasters),
                        "--native-pdfs",
                        str(pdfs),
                        "--ghostscript",
                        "ghostscript-unused-in-test",
                        "--work-dir",
                        str(Path(folder) / "work"),
                        "--json-report",
                        str(Path(folder) / "report.json"),
                        "--markdown-report",
                        str(Path(folder) / "report.md"),
                    ]
                )
            self.assertEqual(code, 1)


if __name__ == "__main__":
    unittest.main()
