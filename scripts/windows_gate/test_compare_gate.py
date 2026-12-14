import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from PIL import Image

SCRIPT = Path(__file__).with_name("compare_gate.py")


def write_image(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    Image.new("RGB", (32, 32), (value, value, value)).save(path)


def write_case(root, samples, pages, images, pdfium_errors=None):
    root = Path(root)
    for directory in ("raster150", "pdfium150"):
        (root / directory).mkdir(parents=True, exist_ok=True)
    for relative, value in images.items():
        write_image(root / relative, value)
    (root / "windows-gate-manifest.json").write_text(
        json.dumps({"samples": samples, "pages": pages}), encoding="utf-8"
    )
    (root / "pdfium150-manifest.json").write_text(
        json.dumps({"errors": pdfium_errors or []}), encoding="utf-8"
    )


def sample(stem="sample", pages=1, error=None):
    return {
        "stem": stem,
        "slug": stem,
        "kind": "blank",
        "pages": pages,
        "error": error,
        "pdf_bytes_equal": True,
        "pdf_sha256": "a",
        "pdf_repeat_sha256": "a",
    }


def page(stem="sample", number=1):
    return {"stem": stem, "page": number, "file": f"{stem}-page-{number:02d}.png"}


def images_for(stem="sample", pages=1, raster_value=255, pdfium_value=255):
    images = {}
    for number in range(1, pages + 1):
        name = f"{stem}-page-{number:02d}.png"
        images[f"raster150/{name}"] = raster_value
        images[f"pdfium150/{name}"] = pdfium_value
    return images


class CompareGateFailClosedTests(unittest.TestCase):
    def run_gate(self, root):
        return subprocess.run(
            [sys.executable, str(SCRIPT), str(root)],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )

    def test_matching_single_sample_passes(self):
        with tempfile.TemporaryDirectory() as directory:
            write_case(directory, [sample()], [page()], images_for())
            result = self.run_gate(directory)
            self.assertEqual(result.returncode, 0, result.stderr + result.stdout)
            report = json.loads((Path(directory) / "windows-gate-report.json").read_text(encoding="utf-8"))
            self.assertEqual(report["fail_closed_errors"], [])

    def test_black_against_white_fails_sample_and_page(self):
        with tempfile.TemporaryDirectory() as directory:
            write_case(directory, [sample()], [page()], images_for(raster_value=0, pdfium_value=255))
            result = self.run_gate(directory)
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertIn("sample(s) failed", result.stderr)
            self.assertIn("page(s) failed", result.stderr)

    def test_zero_samples_fail(self):
        with tempfile.TemporaryDirectory() as directory:
            write_case(directory, [], [], {})
            result = self.run_gate(directory)
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertIn("zero samples", result.stderr)

    def test_generation_error_fails_even_when_images_match(self):
        with tempfile.TemporaryDirectory() as directory:
            write_case(directory, [sample(error="planted generation error")], [page()], images_for())
            result = self.run_gate(directory)
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertIn("generation error", result.stderr)

    def test_pdfium_error_fails_even_when_images_match(self):
        with tempfile.TemporaryDirectory() as directory:
            write_case(
                directory,
                [sample()],
                [page()],
                images_for(),
                pdfium_errors=[{"stem": "sample", "error": "planted pdfium error"}],
            )
            result = self.run_gate(directory)
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertIn("pdfium error", result.stderr)

    def test_wrong_page_control_that_is_not_rejected_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            write_case(directory, [sample(pages=2)], [page(number=1), page(number=2)], images_for(pages=2))
            result = self.run_gate(directory)
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertIn("wrong-page control(s) were not rejected", result.stderr)


    def test_wrong_form_control_that_is_not_rejected_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            samples = [sample("form-a"), sample("form-b")]
            pages = [page("form-a"), page("form-b")]
            images = images_for("form-a") | images_for("form-b")
            write_case(directory, samples, pages, images)
            result = self.run_gate(directory)
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertIn("wrong-form control(s) were not rejected", result.stderr)

if __name__ == "__main__":
    unittest.main()
