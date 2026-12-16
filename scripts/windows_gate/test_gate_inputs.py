import hashlib
import json
import os
import sys
import tempfile
import time
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import merge_manifests  # noqa: E402
import run_windows_gate  # noqa: E402


def write_json(path, value):
    path.write_text(json.dumps(value), encoding="utf-8")


def shard_manifest(stems):
    return {
        "samples": [{"stem": stem, "kind": "blank", "slug": stem} for stem in stems],
        "pages": [{"stem": stem, "page": 1, "file": f"{stem}-page-01.png"} for stem in stems],
    }


class MergeManifestsTests(unittest.TestCase):
    def plan(self, base, shards, started=None):
        write_json(
            base / "windows-gate-shard-plan.json",
            {"run_id": "run-1", "started": time.time() - 5 if started is None else started, "shards": shards},
        )

    def test_this_runs_shards_merge(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            self.plan(base, {"0": ["a", "c"], "1": ["b"]})
            write_json(base / "windows-gate-manifest-shard0.json", shard_manifest(["a", "c"]))
            write_json(base / "windows-gate-manifest-shard1.json", shard_manifest(["b"]))
            self.assertEqual(merge_manifests.merge(base), [])
            merged = json.loads((base / "windows-gate-manifest.json").read_text(encoding="utf-8"))
            self.assertEqual([sample["stem"] for sample in merged["samples"]], ["a", "b", "c"])

    def test_leftover_shard_from_an_earlier_run_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            self.plan(base, {"0": ["a"]})
            write_json(base / "windows-gate-manifest-shard0.json", shard_manifest(["a"]))
            write_json(base / "windows-gate-manifest-shard7.json", shard_manifest(["stale"]))
            errors = merge_manifests.merge(base)
            self.assertTrue(any("shard7" in error and "not a shard of run" in error for error in errors), errors)
            self.assertFalse((base / "windows-gate-manifest.json").exists())

    def test_shard_older_than_the_run_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            path = base / "windows-gate-manifest-shard0.json"
            write_json(path, shard_manifest(["a"]))
            old = time.time() - 3600
            os.utime(path, (old, old))
            self.plan(base, {"0": ["a"]}, started=time.time() - 60)
            errors = merge_manifests.merge(base)
            self.assertTrue(any("older than run" in error for error in errors), errors)

    def test_missing_shard_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            self.plan(base, {"0": ["a"], "1": ["b"]})
            write_json(base / "windows-gate-manifest-shard0.json", shard_manifest(["a"]))
            errors = merge_manifests.merge(base)
            self.assertTrue(any("shard 1 of run" in error and "wrote no manifest" in error for error in errors), errors)

    def test_shard_with_other_stems_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            self.plan(base, {"0": ["a", "b"]})
            write_json(base / "windows-gate-manifest-shard0.json", shard_manifest(["a"]))
            errors = merge_manifests.merge(base)
            self.assertTrue(any("missing ['b']" in error for error in errors), errors)


class CorpusPinTests(unittest.TestCase):
    def corpus(self, directory, blank=("2550m", "2551q"), filled=("one", "two")):
        root = Path(directory) / "repo"
        (root / "sheets").mkdir(parents=True)
        for stem in blank:
            (root / "sheets" / f"{stem}.json").write_text("{}", encoding="utf-8")
        inputs = Path(directory) / "inputs"
        inputs.mkdir()
        pinned = {}
        for stem in filled:
            body = json.dumps({"slug": "2550m", "print_map_fields": {}}).encode("utf-8")
            (inputs / f"{stem}.print-input.json").write_bytes(body)
            pinned[f"{stem}.print-input.json"] = hashlib.sha256(body).hexdigest()
        pin = Path(directory) / "pin.json"
        write_json(pin, {"blank_stems": list(blank), "filled_inputs": pinned})
        return root, inputs, pin

    def test_exact_corpus_passes(self):
        with tempfile.TemporaryDirectory() as directory:
            root, inputs, pin = self.corpus(directory)
            blank, filled, errors = run_windows_gate.check_corpus(root, inputs, pin)
            self.assertEqual(errors, [])
            self.assertEqual((blank, filled), (["2550m", "2551q"], ["one", "two"]))

    def test_missing_filled_input_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            root, inputs, pin = self.corpus(directory)
            (inputs / "two.print-input.json").unlink()
            _, _, errors = run_windows_gate.check_corpus(root, inputs, pin)
            self.assertTrue(any("missing ['two.print-input.json']" in error for error in errors), errors)

    def test_extra_filled_input_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            root, inputs, pin = self.corpus(directory)
            (inputs / "three.print-input.json").write_text("{}", encoding="utf-8")
            _, _, errors = run_windows_gate.check_corpus(root, inputs, pin)
            self.assertTrue(any("extra ['three.print-input.json']" in error for error in errors), errors)

    def test_changed_filled_input_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            root, inputs, pin = self.corpus(directory)
            (inputs / "one.print-input.json").write_text('{"slug": "changed"}', encoding="utf-8")
            _, _, errors = run_windows_gate.check_corpus(root, inputs, pin)
            self.assertTrue(any("changed since they were pinned: ['one.print-input.json']" in error for error in errors), errors)

    def test_windows_line_endings_match_the_pin(self):
        with tempfile.TemporaryDirectory() as directory:
            root, inputs, pin = self.corpus(directory)
            path = inputs / "one.print-input.json"
            path.write_bytes(path.read_bytes().replace(b"\n", b"\r\n") + b"\r\n")
            _, _, errors = run_windows_gate.check_corpus(root, inputs, pin)
            self.assertTrue(any("changed" in error for error in errors), "a trailing line the pin lacks is a change")
            body = json.dumps({"slug": "2550m", "print_map_fields": {}}, indent=1).encode("utf-8")
            path.write_bytes(body)
            pinned = json.loads(pin.read_text(encoding="utf-8"))
            pinned["filled_inputs"]["one.print-input.json"] = hashlib.sha256(body).hexdigest()
            write_json(pin, pinned)
            path.write_bytes(body.replace(b"\n", b"\r\n"))
            _, _, errors = run_windows_gate.check_corpus(root, inputs, pin)
            self.assertEqual(errors, [])

    def test_extra_blank_sheet_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            root, inputs, pin = self.corpus(directory)
            (root / "sheets" / "9999.json").write_text("{}", encoding="utf-8")
            _, _, errors = run_windows_gate.check_corpus(root, inputs, pin)
            self.assertTrue(any("extra ['9999']" in error for error in errors), errors)

    def test_the_committed_pin_names_44_blank_sheets_and_80_filled_inputs(self):
        pin = json.loads(run_windows_gate.CORPUS_PIN.read_text(encoding="utf-8"))
        self.assertEqual(len(pin["blank_stems"]), 44)
        self.assertEqual(len(pin["filled_inputs"]), 80)
        root = Path(__file__).resolve().parents[2]
        self.assertEqual(sorted(path.stem for path in (root / "sheets").glob("*.json")), sorted(pin["blank_stems"]))
        blank, filled, errors = run_windows_gate.check_corpus(root, root / pin["filled_inputs_source"]["path"])
        self.assertEqual(errors, [])
        self.assertEqual(len(blank), 44)
        self.assertEqual(len(filled), 80)


if __name__ == "__main__":
    unittest.main()
