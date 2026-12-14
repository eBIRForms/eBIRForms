"""Unit tests for scripts/e2e/compare_shots.py on tiny generated images.

Skipped whole-file when Pillow is absent: the scripts lane runs on machines without it
(`python -m unittest discover -s scripts/tests` must still exit 0 there)."""

import json
import os
import sys
import tempfile
import unittest
from datetime import date
from unittest import mock

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "e2e"))

try:
    from PIL import Image
    import compare_shots
    HAVE_PIL = True
except ImportError:
    HAVE_PIL = False


def make_image(path, size=(8, 6), color=(10, 20, 30), changed=None):
    img = Image.new("RGB", size, color)
    if changed:
        img.putpixel(changed[0], changed[1])
    img.save(path)


class GrandfatheredProofsListTests(unittest.TestCase):
    def test_the_allowlist_can_only_shrink_after_this_pr(self):
        repo = os.path.normpath(os.path.join(os.path.dirname(__file__), "..", ".."))
        path = os.path.join(repo, "scripts", "e2e", "grandfathered-proofs.json")
        with open(path, encoding="utf-8") as fh:
            data = json.load(fh)
        entries = data.get("entries")
        self.assertIsInstance(entries, list)
        expected = {
            ("docs/proof/451/windows/10-queue-send", "folder", "recipe drift"): ("s13", "s20", "s23", "s24"),
            ("docs/proof/531/android/client-relaunch-return", "folder", "real gap"): ("s3",),
            ("docs/proof/531/android/owner-return", "folder", "real gap"): ("s3",),
            ("docs/proof/765/macos-after-c47/02-sign-up", "folder", "recipe drift"): ("s14", "s19"),
            ("docs/proof/771/macos-smoke/02-sign-up", "folder", "recipe drift"): ("s14", "s19"),
            ("docs/proof/771/macos-smoke/09-queue", "folder", "recipe drift"):
                ("s1", "s3", "s6", "s7", "s8", "s11"),
            ("docs/proof/531/android", "folder", "no report.json"): (),
            ("docs/proof/734/windows", "folder", "no report.json"): (),
            ("docs/proof/1041/after-receipt.json", "artifact", "recipe drift"): ("s15",),
            ("docs/proof/530/lock-forgot/lock-forgot-receipt.json", "artifact", "recipe drift"): ("s5",),
            ("docs/proof/e2e-recipes-refresh/windows/no-send-queue-receipt.json", "artifact", "recipe drift"):
                ("s13", "s20", "s23"),
            ("docs/proof/e2e-recipes-refresh/windows/queue-send-receipt.json", "artifact", "recipe drift"):
                ("s13", "s20", "s23", "s24"),
        }
        expected_evidence_folders = {
            "docs/proof/1041/after-receipt.json": "04-windows-hello-no-hardware",
            "docs/proof/530/lock-forgot/lock-forgot-receipt.json": "02-lock-forgot-mock",
            "docs/proof/e2e-recipes-refresh/windows/no-send-queue-receipt.json": "10-queue",
            "docs/proof/e2e-recipes-refresh/windows/queue-send-receipt.json": "09-queue-send",
        }
        actual = set()
        cutoff = date(2026, 12, 14)
        for entry in entries:
            key = (entry.get("path"), entry.get("kind"), entry.get("reason"))
            actual.add(key)
            self.assertIn(key, expected)
            self.assertEqual(tuple(entry.get("steps") or ()), expected[key])
            if key[1] == "artifact":
                self.assertEqual(entry.get("evidence_folder"), expected_evidence_folders[key[0]])
            self.assertLessEqual(date.fromisoformat(entry.get("added", "9999-01-01")), cutoff)
            self.assertTrue(os.path.exists(os.path.join(repo, *key[0].split("/"))), key[0])
        self.assertEqual(len(actual), len(entries))
        self.assertLessEqual(len(entries), len(expected))


@unittest.skipUnless(HAVE_PIL, "Pillow not installed")
class CompareShotsTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.a = os.path.join(self.tmp, "run-a")
        self.b = os.path.join(self.tmp, "run-b")
        for run in (self.a, self.b):
            os.makedirs(os.path.join(run, "01-recipe"))
            with open(os.path.join(run, "report.json"), "w", encoding="utf-8") as fh:
                json.dump({"recipes": []}, fh)

    def test_identical_pair(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"))
        result = compare_shots.compare_runs(self.a, self.b)
        self.assertTrue(result["rows"][0]["identical"])
        self.assertEqual(result["rows"][0]["diff_pixels"], 0)

    def test_one_pixel_differs_with_box(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((3, 2), (99, 0, 0)))
        row = compare_shots.compare_runs(self.a, self.b)["rows"][0]
        self.assertFalse(row["identical"])
        self.assertEqual(row["diff_pixels"], 1)
        self.assertEqual(row["bbox"], [3, 2, 4, 3])

    def test_single_channel_small_change_counts(self):
        # luminance of (10,20,30) vs (10,20,34) rounds to equal on some weights: any-band must still count it
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((3, 2), (10, 20, 34)))
        row = compare_shots.compare_runs(self.a, self.b)["rows"][0]
        self.assertFalse(row["identical"])
        self.assertEqual(row["diff_pixels"], 1)

    def test_size_difference(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"), size=(8, 6))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), size=(9, 6))
        self.assertFalse(compare_shots.compare_runs(self.a, self.b)["rows"][0]["same_size"])

    def test_mask_top_ignores_top_rows(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((0, 0), (99, 0, 0)))
        self.assertTrue(compare_shots.compare_runs(self.a, self.b, mask_top=2)["rows"][0]["identical"])
        self.assertFalse(compare_shots.compare_runs(self.a, self.b)["rows"][0]["identical"])

    def test_mask_bottom_ignores_bottom_rows(self):
        size = (8, 6)
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"), size=size)
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), size=size, changed=((0, 5), (99, 0, 0)))
        self.assertTrue(compare_shots.compare_runs(self.a, self.b, mask_bottom=2)["rows"][0]["identical"])
        self.assertFalse(compare_shots.compare_runs(self.a, self.b)["rows"][0]["identical"])

    def test_only_in_one_run(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        os.makedirs(os.path.join(self.b, "02-other"))
        make_image(os.path.join(self.b, "02-other", "001-s1.png"))
        result = compare_shots.compare_runs(self.a, self.b)
        self.assertEqual(len(result["only_before"]), 1)
        self.assertEqual(len(result["only_after"]), 1)

    def test_side_by_side_written_for_differing_pair(self):
        out = os.path.join(self.tmp, "out")
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        compare_shots.compare_runs(self.a, self.b, out)
        written = os.path.join(out, "01-recipe_001-s1.png")
        self.assertTrue(os.path.isfile(written))
        with Image.open(written) as image:
            self.assertEqual(image.size, (8 * 2 + 8, 6))
        self.assertTrue(os.path.isfile(os.path.join(out, "compare.json")))

    def test_slice_subfolders_do_not_collide_and_failure_png_skipped(self):
        for run in (self.a, self.b):
            for slice_dir in ("slice-1-shots", "slice-2-shots"):
                os.makedirs(os.path.join(run, "01-recipe", slice_dir))
                make_image(os.path.join(run, "01-recipe", slice_dir, "001-s1.png"))
            make_image(os.path.join(run, "01-recipe", "failure.png"), changed=((0, 0), (200, 0, 0)))
        result = compare_shots.compare_runs(self.a, self.b)
        keys = [row["pair"] for row in result["rows"]]
        self.assertEqual(len(keys), 2)
        self.assertTrue(all("failure" not in key for key in keys))

    def test_main_exit_codes_and_out_refusal(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        self.assertEqual(compare_shots.main([self.a, self.b]), 1)
        self.assertEqual(compare_shots.main([self.a, self.b, "--allow-diff"]), 0)
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"))
        self.assertEqual(compare_shots.main([self.a, self.b]), 0)
        with self.assertRaises(SystemExit) as raised:
            compare_shots.main([self.a, self.b, "--out", os.path.join(self.a, "out")])
        self.assertNotEqual(raised.exception.code, 0)

    def test_proof_mode_fails_a_pixel_identical_declared_pair_naming_both_files(self):
        pair = "01-recipe/001-s1.png"
        before = os.path.join(self.a, "01-recipe", "001-s1.png")
        after = os.path.join(self.b, "01-recipe", "001-s1.png")
        make_image(before)
        make_image(after)
        result = compare_shots.compare_runs(self.a, self.b, proof=[pair])
        self.assertEqual(len(result["proof_problems"]), 1)
        problem = result["proof_problems"][0]
        self.assertIn(before, problem)
        self.assertIn(after, problem)
        self.assertIn("pixel-identical", problem)
        self.assertEqual(compare_shots.main([self.a, self.b, "--proof", pair, "--allow-diff"]), 1)

    def test_proof_mode_uses_pixels_not_bytes(self):
        pair = "01-recipe/001-s1.png"
        before = os.path.join(self.a, "01-recipe", "001-s1.png")
        after = os.path.join(self.b, "01-recipe", "001-s1.png")
        make_image(before)
        make_image(after)
        with open(after, "ab") as fh:
            fh.write(b"different bytes, same decodable prefix")
        result = compare_shots.compare_runs(self.a, self.b, proof=[pair])
        self.assertEqual(len(result["proof_problems"]), 1)
        self.assertIn("pixel-identical", result["proof_problems"][0])

    def test_proof_mode_allows_a_visual_difference(self):
        pair = "01-recipe/001-s1.png"
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        self.assertEqual(compare_shots.compare_runs(self.a, self.b, proof=[pair])["proof_problems"], [])
        self.assertEqual(compare_shots.main([self.a, self.b, "--proof", pair]), 0)

    def test_proof_mode_accepts_a_recipe_folder_as_the_declaration(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        result = compare_shots.compare_runs(self.a, self.b, proof=["01-recipe"])
        self.assertEqual(result["proof_problems"], [])

    def test_proof_mode_ignores_undeclared_identical_and_one_sided_shots(self):
        pair = "01-recipe/001-s1.png"
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        for run in (self.a, self.b):
            os.makedirs(os.path.join(run, "02-untouched"))
            make_image(os.path.join(run, "02-untouched", "001-s1.png"))
        make_image(os.path.join(self.a, "01-recipe", "002-only-before.png"))
        result = compare_shots.compare_runs(self.a, self.b, proof=[pair])
        self.assertEqual(result["proof_problems"], [])
        self.assertEqual(compare_shots.main([self.a, self.b, "--proof", pair]), 0)

    def test_proof_mode_fails_a_declared_pair_missing_from_one_run(self):
        pair = "01-recipe/001-s1.png"
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        os.makedirs(os.path.join(self.b, "02-other"))
        make_image(os.path.join(self.b, "02-other", "001-s1.png"))
        result = compare_shots.compare_runs(self.a, self.b, proof=[pair])
        self.assertEqual(len(result["proof_problems"]), 1)
        self.assertIn("missing from the after run", result["proof_problems"][0])

    def test_proof_mode_fails_an_unreadable_declared_capture(self):
        pair = "01-recipe/001-s1.png"
        with open(os.path.join(self.a, "01-recipe", "001-s1.png"), "wb") as fh:
            fh.write(b"")
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"))
        result = compare_shots.compare_runs(self.a, self.b, proof=[pair])
        self.assertEqual(len(result["proof_problems"]), 1)
        self.assertIn("missing or unreadable", result["proof_problems"][0])
        self.assertEqual(compare_shots.main([self.a, self.b, "--proof", pair]), 1)

    def test_proof_mode_escalates_a_runner_capture_warning_for_a_declared_pair(self):
        pair = "01-recipe/001-s1.png"
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        report = {"recipes": [{"capture_warnings": [
            {"capture": pair, "warning": "capture is 1150x750 px, not its window's logical 1440x900"}]}]}
        for root in (self.a, self.b):
            with open(os.path.join(root, "report.json"), "w", encoding="utf-8") as fh:
                json.dump(report, fh)
        result = compare_shots.compare_runs(self.a, self.b, proof=[pair])
        self.assertEqual(len(result["proof_problems"]), 2)
        self.assertTrue(any("capture warning in the before run" in p for p in result["proof_problems"]))
        self.assertTrue(any("capture warning in the after run" in p for p in result["proof_problems"]))

    def test_proof_mode_escalates_a_pathless_missing_capture_warning_in_a_declared_folder(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        report = {"recipes": [{"name": "recipe", "capture_warnings": [
            {"step": "s2", "capture": None, "warning": "capture is missing"}]}]}
        for root in (self.a, self.b):
            with open(os.path.join(root, "report.json"), "w", encoding="utf-8") as fh:
                json.dump(report, fh)
        result = compare_shots.compare_runs(self.a, self.b, proof=["01-recipe"])
        self.assertEqual(len(result["proof_problems"]), 2)
        self.assertTrue(any("01-recipe: capture warning in the before run" in p
                            for p in result["proof_problems"]))
        self.assertTrue(any("01-recipe: capture warning in the after run" in p
                            for p in result["proof_problems"]))
        self.assertEqual(compare_shots.main([self.a, self.b, "--proof", "01-recipe"]), 1)

    def test_a_grandfathered_capture_warning_reports_and_passes(self):
        repo = os.path.join(self.tmp, "repo")
        before = os.path.join(repo, "docs", "proof", "listed-run")
        after = os.path.join(self.tmp, "after-listed-run")
        for run in (before, after):
            os.makedirs(os.path.join(run, "01-recipe"))
        make_image(os.path.join(before, "01-recipe", "001-s1.png"))
        make_image(os.path.join(after, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        warning_report = {"recipes": [{"name": "recipe", "evidence_folder": "01-recipe", "capture_warnings": [
            {"step": "s2", "capture": None, "warning": "capture is missing"}]}]}
        with open(os.path.join(before, "report.json"), "w", encoding="utf-8") as fh:
            json.dump(warning_report, fh)
        with open(os.path.join(after, "report.json"), "w", encoding="utf-8") as fh:
            json.dump({"recipes": []}, fh)
        entry = {"path": "docs/proof/listed-run/01-recipe", "kind": "folder", "reason": "recipe drift",
                 "steps": ["s2"]}
        with mock.patch.object(compare_shots, "REPO_ROOT", repo):
            strict = compare_shots.compare_runs(before, after, proof=["01-recipe"], grandfathered=[])
            self.assertEqual(len(strict["proof_problems"]), 1)
            wrong_step = compare_shots.compare_runs(before, after, proof=["01-recipe"],
                                                    grandfathered=[dict(entry, steps=["s3"])])
            self.assertEqual(len(wrong_step["proof_problems"]), 1)
            result = compare_shots.compare_runs(before, after, proof=["01-recipe"], grandfathered=[entry])
        self.assertEqual(result["proof_problems"], [])
        self.assertEqual(result["proof_notes"], ["docs/proof/listed-run/01-recipe: grandfathered: recipe drift"])

    def test_a_grandfathered_artifact_uses_its_recorded_evidence_folder(self):
        repo = os.path.join(self.tmp, "repo")
        before = os.path.join(repo, "docs", "proof", "artifact-proof")
        after = os.path.join(self.tmp, "after-artifact-proof")
        for run in (before, after):
            os.makedirs(os.path.join(run, "04-thing"))
        make_image(os.path.join(before, "04-thing", "001-s1.png"))
        make_image(os.path.join(after, "04-thing", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        warning_report = {"recipes": [{"name": "thing", "evidence_folder": "04-thing", "capture_warnings": [
            {"step": "s15", "capture": None, "warning": "capture is missing"}]}]}
        with open(os.path.join(before, "report.json"), "w", encoding="utf-8") as fh:
            json.dump(warning_report, fh)
        with open(os.path.join(after, "report.json"), "w", encoding="utf-8") as fh:
            json.dump({"recipes": []}, fh)
        entry = {"path": "docs/proof/artifact-proof/after-receipt.json", "kind": "artifact",
                 "reason": "recipe drift", "steps": ["s15"], "evidence_folder": "04-thing"}
        with mock.patch.object(compare_shots, "REPO_ROOT", repo):
            strict = compare_shots.compare_runs(before, after, proof=["04-thing"], grandfathered=[])
            self.assertEqual(len(strict["proof_problems"]), 1)
            result = compare_shots.compare_runs(before, after, proof=["04-thing"], grandfathered=[entry])
        self.assertEqual(result["proof_problems"], [])
        self.assertEqual(result["proof_notes"],
                         ["docs/proof/artifact-proof/after-receipt.json: grandfathered: recipe drift"])

    def test_a_grandfathered_missing_report_reports_and_passes(self):
        repo = os.path.join(self.tmp, "repo")
        before = os.path.join(repo, "docs", "proof", "no-report-run")
        after = os.path.join(self.tmp, "after-no-report-run")
        for run in (before, after):
            os.makedirs(os.path.join(run, "01-recipe"))
        make_image(os.path.join(before, "01-recipe", "001-s1.png"))
        make_image(os.path.join(after, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        with open(os.path.join(after, "report.json"), "w", encoding="utf-8") as fh:
            json.dump({"recipes": []}, fh)
        entry = {"path": "docs/proof/no-report-run", "kind": "folder", "reason": "no report.json"}
        with mock.patch.object(compare_shots, "REPO_ROOT", repo):
            strict = compare_shots.compare_runs(before, after, proof=["01-recipe"], grandfathered=[])
            self.assertEqual(len(strict["proof_problems"]), 1)
            result = compare_shots.compare_runs(before, after, proof=["01-recipe"], grandfathered=[entry])
        self.assertEqual(result["proof_problems"], [])
        self.assertEqual(result["proof_notes"], ["docs/proof/no-report-run: grandfathered: no report.json"])

    def test_proof_mode_missing_or_corrupt_report_fails(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        for run in (self.a, self.b):
            os.remove(os.path.join(run, "report.json"))
        result = compare_shots.compare_runs(self.a, self.b, proof=["01-recipe"])
        self.assertEqual(len(result["proof_problems"]), 2)
        self.assertTrue(any("before run" in p and "report.json is missing or unreadable" in p
                            for p in result["proof_problems"]))
        self.assertTrue(any("after run" in p and "report.json is missing or unreadable" in p
                            for p in result["proof_problems"]))
        with open(os.path.join(self.a, "report.json"), "w", encoding="utf-8") as fh:
            fh.write("not json")
        with open(os.path.join(self.b, "report.json"), "w", encoding="utf-8") as fh:
            json.dump({"recipes": []}, fh)
        result = compare_shots.compare_runs(self.a, self.b, proof=["01-recipe"])
        self.assertEqual(len(result["proof_problems"]), 1)
        self.assertIn("before run", result["proof_problems"][0])
        self.assertIn("missing or unreadable", result["proof_problems"][0])
        self.assertEqual(compare_shots.main([self.a, self.b, "--proof", "01-recipe"]), 1)

    def test_proof_mode_reads_a_report_in_the_parent_folder(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        for run in (self.a, self.b):
            os.remove(os.path.join(run, "report.json"))
        report = {"recipes": [{"name": "recipe", "capture_warnings": [
            {"step": "s2", "capture": None, "warning": "capture is missing"}]}]}
        with open(os.path.join(self.tmp, "report.json"), "w", encoding="utf-8") as fh:
            json.dump(report, fh)
        result = compare_shots.compare_runs(self.a, self.b, proof=["01-recipe"])
        self.assertEqual(len(result["proof_problems"]), 2)
        self.assertTrue(any("at s2" in p for p in result["proof_problems"]))

    def test_proof_mode_rejects_a_non_object_report_cleanly(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        for root in (self.a, self.b):
            with open(os.path.join(root, "report.json"), "w", encoding="utf-8") as fh:
                json.dump([], fh)
        result = compare_shots.compare_runs(self.a, self.b, proof=["01-recipe"])
        self.assertEqual(len(result["proof_problems"]), 2)
        self.assertTrue(all("not a JSON object" in p for p in result["proof_problems"]))

    def test_pathless_warning_in_an_undeclared_folder_stays_green(self):
        for run in (self.a, self.b):
            os.makedirs(os.path.join(run, "02-other"))
        make_image(os.path.join(self.a, "02-other", "001-s1.png"))
        make_image(os.path.join(self.b, "02-other", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        for run in (self.a, self.b):
            report = {"recipes": [{"name": "recipe", "capture_warnings": [
                {"step": "s2", "capture": None, "warning": "capture is missing"}]}]}
            with open(os.path.join(run, "report.json"), "w", encoding="utf-8") as fh:
                json.dump(report, fh)
        result = compare_shots.compare_runs(self.a, self.b, proof=["02-other"])
        self.assertEqual(result["proof_problems"], [])
        self.assertEqual(compare_shots.main([self.a, self.b, "--proof", "02-other"]), 0)

    def test_an_empty_warning_still_fails_with_its_step_id(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        report = {"recipes": [{"name": "recipe", "capture_warnings": [
            {"step": "s2", "capture": None, "warning": ""}]}]}
        for root in (self.a, self.b):
            with open(os.path.join(root, "report.json"), "w", encoding="utf-8") as fh:
                json.dump(report, fh)
        result = compare_shots.compare_runs(self.a, self.b, proof=["01-recipe"])
        self.assertEqual(len(result["proof_problems"]), 2)
        self.assertTrue(all("at s2" in p and "without details" in p for p in result["proof_problems"]))

    def test_an_ambiguous_legacy_folder_still_escalates_a_pathless_warning(self):
        for run in (self.a, self.b):
            os.makedirs(os.path.join(run, "02-recipe"))
        make_image(os.path.join(self.a, "02-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "02-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        for run in (self.a, self.b):
            report = {"recipes": [{"name": "recipe", "capture_warnings": [
                {"step": "s2", "capture": None, "warning": "capture is missing"}]}]}
            with open(os.path.join(run, "report.json"), "w", encoding="utf-8") as fh:
                json.dump(report, fh)
        result = compare_shots.compare_runs(self.a, self.b, proof=["02-recipe"])
        self.assertEqual(len(result["proof_problems"]), 2)
        self.assertTrue(all(p.startswith("02-recipe:") for p in result["proof_problems"]))

    def test_proof_mode_fails_a_one_sided_capture_under_a_declared_folder(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        make_image(os.path.join(self.a, "01-recipe", "002-s2.png"))
        result = compare_shots.compare_runs(self.a, self.b, proof=["01-recipe"])
        self.assertEqual(len(result["proof_problems"]), 1)
        self.assertIn("01-recipe/002-s2.png", result["proof_problems"][0])
        self.assertIn("missing from the after run", result["proof_problems"][0])
        self.assertEqual(compare_shots.main([self.a, self.b, "--proof", "01-recipe"]), 1)

    def test_proof_mode_fails_a_declared_pair_whose_pixel_sizes_differ(self):
        pair = "01-recipe/001-s1.png"
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"), size=(8, 6))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), size=(9, 6))
        result = compare_shots.compare_runs(self.a, self.b, proof=[pair])
        self.assertEqual(len(result["proof_problems"]), 1)
        self.assertIn("differ in pixel size", result["proof_problems"][0])
        self.assertEqual(compare_shots.main([self.a, self.b, "--proof", pair]), 1)

    def test_a_syntax_error_comparing_a_declared_pair_is_a_proof_failure(self):
        pair = "01-recipe/001-s1.png"
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"))
        with mock.patch.object(compare_shots, "compare_pair", side_effect=SyntaxError("bad PNG")):
            result = compare_shots.compare_runs(self.a, self.b, proof=[pair])
        self.assertEqual(len(result["proof_problems"]), 1)
        self.assertIn("missing or unreadable", result["proof_problems"][0])

    def test_main_refuses_missing_or_empty_inputs_even_allowing_diffs(self):
        missing = os.path.join(self.tmp, "missing")
        with self.assertRaises(SystemExit):
            compare_shots.main([missing, self.b, "--allow-diff"])
        with self.assertRaises(SystemExit):
            compare_shots.main([self.a, self.b, "--allow-diff"])
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        with self.assertRaises(SystemExit):
            compare_shots.main([self.a, self.b, "--allow-diff"])

    def test_out_equal_to_an_input_is_refused(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"))
        for root in (self.a, self.b):
            with self.assertRaises(SystemExit):
                compare_shots.main([self.a, self.b, "--out", root])

    def test_rerun_removes_only_its_own_stale_side_by_side(self):
        out = os.path.join(self.tmp, "out")
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        compare_shots.compare_runs(self.a, self.b, out)
        written = os.path.join(out, "01-recipe_001-s1.png")
        unrelated = os.path.join(out, "unrelated.png")
        make_image(unrelated)
        self.assertTrue(os.path.isfile(written))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"))
        compare_shots.compare_runs(self.a, self.b, out)
        self.assertFalse(os.path.exists(written))
        self.assertTrue(os.path.isfile(unrelated))


if __name__ == "__main__":
    unittest.main()
