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

    def run_gate_expect(self, root, stems):
        expect = Path(root) / "expected.json"
        expect.write_text(json.dumps({"stems": stems}), encoding="utf-8")
        return subprocess.run(
            [sys.executable, str(SCRIPT), str(root), "--expect", str(expect)],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )

    def write_rule_case(self, directory, shift):
        # A 12-px black rule; the native raster has it moved right by shift pixels.
        write_case(directory, [sample()], [page()], {})
        for side, offset in (("pdfium150", 0), ("raster150", shift)):
            image = Image.new("RGB", (120, 120), (255, 255, 255))
            for x in range(50 + offset, 62 + offset):
                for y in range(120):
                    image.putpixel((x, y), (0, 0, 0))
            image.save(Path(directory) / side / "sample-page-01.png")

    def test_shift_beyond_three_pixels_fails_in_pixels(self):
        with tempfile.TemporaryDirectory() as directory:
            self.write_rule_case(directory, 4)
            result = self.run_gate(directory)
            self.assertNotEqual(result.returncode, 0, result.stdout)
            report = json.loads((Path(directory) / "windows-gate-report.json").read_text(encoding="utf-8"))
            self.assertEqual((report["pages"][0]["shift_x"], report["pages"][0]["shift_y"]), (4, 0))
            self.assertFalse(report["pages"][0]["pass"])

    def test_shift_within_three_pixels_passes(self):
        with tempfile.TemporaryDirectory() as directory:
            self.write_rule_case(directory, 2)
            result = self.run_gate(directory)
            self.assertEqual(result.returncode, 0, result.stderr + result.stdout)
            report = json.loads((Path(directory) / "windows-gate-report.json").read_text(encoding="utf-8"))
            self.assertEqual(report["pages"][0]["shift_x"], 2)

    def test_extra_pdfium_page_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            images = images_for() | {"pdfium150/sample-page-02.png": 255}
            write_case(directory, [sample()], [page()], images)
            result = self.run_gate(directory)
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertIn("different page counts", result.stderr)

    def test_missing_pdfium_page_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            images = images_for(pages=2)
            del images["pdfium150/sample-page-02.png"]
            write_case(directory, [sample(pages=2)], [page(number=1), page(number=2)], images)
            result = self.run_gate(directory)
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertIn("different page counts", result.stderr)

    def test_sample_missing_from_the_pinned_corpus_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            write_case(directory, [sample()], [page()], images_for())
            result = self.run_gate_expect(directory, ["sample", "pinned-but-not-generated"])
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertIn("corpus differs from the pinned corpus: 1 missing, 0 extra", result.stderr)

    def test_sample_outside_the_pinned_corpus_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            write_case(directory, [sample()], [page()], images_for())
            result = self.run_gate_expect(directory, [])
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertIn("0 missing, 1 extra", result.stderr)

    def test_exact_pinned_corpus_passes(self):
        with tempfile.TemporaryDirectory() as directory:
            write_case(directory, [sample()], [page()], images_for())
            result = self.run_gate_expect(directory, ["sample"])
            self.assertEqual(result.returncode, 0, result.stderr + result.stdout)

if __name__ == "__main__":
    unittest.main()
