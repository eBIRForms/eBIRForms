#!/usr/bin/env python3
"""Regression tests for pinned oracle verification."""

import hashlib
import importlib.util
import json
import tempfile
import unittest
from pathlib import Path

MODULE_PATH = Path(__file__).with_name("run_fidelity_gate.py")
spec = importlib.util.spec_from_file_location("run_fidelity_gate", MODULE_PATH)
run_fidelity_gate = importlib.util.module_from_spec(spec)
spec.loader.exec_module(run_fidelity_gate)


def sha256(data):
    return hashlib.sha256(data).hexdigest()


class OraclePinTest(unittest.TestCase):
    def test_gate_runs_the_production_blank_print_state_identity_test(self):
        source = (Path(__file__).with_name("run_fidelity_gate.py")).read_text(encoding="utf-8")
        self.assertIn("blank_print_input_fixtures_match_production_print_state", source)
        self.assertIn('"bir-app-api"', source)

    def test_report_lists_misplaced_locations_exclusions_and_caption_failures(self):
        summary = {
            "extractor": {"pymupdf": "1.26.0"},
            "totals": {"pass": 0, "misplaced": 1, "missing": 0, "oracle_unmatched": 0},
            "zones": {
                "base": {"misplaced": 1, "median_dx": -2.0, "median_dy": 3.0},
                "strip": {"misplaced": 0, "median_dx": None, "median_dy": None},
            },
            "excluded_text_values_total": 1,
            "excluded_text_values": [
                {"stem": "form-a", "slug": "form-a", "values": ["OMITTED"]}
            ],
            "misplaced_locations": [
                {
                    "stem": "form-a",
                    "slug": "form-a",
                    "value": "123",
                    "zone": "base",
                    "oracle_page": 2,
                    "native_page": 2,
                    "dx": -2.0,
                    "dy": 3.0,
                    "distance": 3.6,
                }
            ],
        }
        captions = {
            "summary": {
                "samples": 2,
                "pass": 1,
                "missing_tokens": 1,
                "extra_tokens": 0,
                "failing_samples": ["form-a"],
            }
        }
        with tempfile.TemporaryDirectory() as temporary:
            out = Path(temporary)
            run_fidelity_gate.write_report(
                out,
                {"samples": []},
                {"blank": {"summary": summary}},
                captions,
                None,
                {"pinned_commit": "commit", "files_checked": 0},
                {},
            )
            report = (out / "fidelity-gate-report.md").read_text(encoding="utf-8")
        self.assertIn("blank caption extraction failures: form-a", report)
        self.assertIn("## Misplaced value locations (fatal)", report)
        self.assertIn("| blank | form-a p2 | 123 | -2.000 / 3.000 |", report)
        self.assertIn("| blank | form-a | OMITTED |", report)


    def test_value_comparison_uses_the_filled_cell_layout_sidecars(self):
        source = (Path(__file__).with_name("run_fidelity_gate.py")).read_text(encoding="utf-8")
        harness = (
            Path(__file__).resolve().parents[2]
            / "crates"
            / "bir-pdf-compare"
            / "src"
            / "bin"
            / "fidelity_gate_harness.rs"
        ).read_text(encoding="utf-8")
        self.assertIn("write_cell_scope", harness)
        self.assertIn(".cells.json", harness)
        self.assertGreaterEqual(source.count('"--cell-scope-dir"'), 2)

    def test_cargo_build_failure_report_is_not_a_fixture_mismatch(self):
        with tempfile.TemporaryDirectory() as temporary:
            out = Path(temporary)
            run_fidelity_gate.write_build_failure_report(
                out,
                "blank production PrintState fixture test",
                {"blank production print-state fixture build": 101},
            )
            report_json = json.loads((out / "fidelity-gate-report.json").read_text(encoding="utf-8"))
            report_md = (out / "fidelity-gate-report.md").read_text(encoding="utf-8")
        self.assertEqual(report_json["failure_kind"], "cargo_build")
        self.assertEqual(report_json["failed_step"], "blank production PrintState fixture test")
        self.assertIn("cargo build failure", report_md)
        self.assertIn("not an oracle or fixture mismatch", report_md)

    def test_workflow_installs_linux_build_dependencies(self):
        root = Path(__file__).resolve().parents[2]
        workflow = (root / ".github" / "workflows" / "linux-print-fidelity-gate.yml").read_text(
            encoding="utf-8"
        )
        self.assertIn("libdbus-1-dev", workflow)
        self.assertIn("pkg-config", workflow)

    def test_workflow_uploads_the_value_and_zero_reports_the_gate_writes(self):
        root = Path(__file__).resolve().parents[2]
        workflow = (root / ".github" / "workflows" / "linux-print-fidelity-gate.yml").read_text(
            encoding="utf-8"
        )
        for name in (
            "blank-values.json",
            "blank-values.csv",
            "filled-values.json",
            "filled-values.csv",
            "blank-oracle-self-values.json",
            "filled-oracle-self-values.json",
            "blank-zero-glyphs.json",
            "blank-zero-oracle-self.json",
        ):
            with self.subTest(artifact=name):
                self.assertIn(name, workflow)

    def make_direct_media(self, root):
        media = Path(root) / "media"
        manifests = {}
        for kind, directory in (("blank", "blank-oracle"), ("filled", "filled-v2")):
            target = media / directory
            target.mkdir(parents=True)
            pdf = f"{kind} pdf bytes".encode()
            input_bytes = f"{kind} input bytes".encode()
            input_name = f"{kind}.print-input.json"
            (target / f"{kind}.pdf").write_bytes(pdf)
            (target / input_name).write_bytes(input_bytes)
            manifest = {
                "artifacts": [
                    {
                        "stem": kind,
                        "pdf_file": f"{kind}.pdf",
                        "pdf_sha256": sha256(pdf),
                        "input_file": input_name,
                        "input_sha256": sha256(input_bytes),
                    }
                ]
            }
            encoded = json.dumps(manifest).encode()
            (target / "manifest.json").write_bytes(encoded)
            manifests[kind] = {
                "path": f"{directory}/manifest.json",
                "sha256": sha256(encoded),
            }
        pin = {
            "commit": "c21b15ff6e2291561fb31e0f29a15395418e6da3",
            "manifests": manifests,
            "blank_print_inputs": {
                "blank.print-input.json": sha256(b"blank input bytes")
            },
            "filled_print_inputs": {
                "filled.print-input.json": sha256(b"filled input bytes")
            },
        }
        pin_path = Path(root) / "oracle-pin.json"
        pin_path.write_text(json.dumps(pin))
        return media, pin_path


    def write_committed_input_tree(self, root, blank_bytes, filled_bytes):
        blank_dir = Path(root) / "scripts/fidelity_gate/blank-print-input"
        filled_dir = Path(root) / "crates/bir-app-api/tests/v2-print-input"
        blank_dir.mkdir(parents=True)
        filled_dir.mkdir(parents=True)
        (blank_dir / "blank.print-input.json").write_bytes(blank_bytes)
        (filled_dir / "filled.print-input.json").write_bytes(filled_bytes)

    def input_pin(self, blank_bytes, filled_bytes):
        return {
            "blank_print_inputs": {"blank.print-input.json": sha256(blank_bytes)},
            "filled_print_inputs": {"filled.print-input.json": sha256(filled_bytes)},
        }

    def test_committed_print_inputs_are_hash_checked_before_generation(self):
        with tempfile.TemporaryDirectory() as temporary:
            blank = b"blank committed input"
            filled = b"filled committed input"
            self.write_committed_input_tree(temporary, blank, filled)
            self.assertEqual(
                run_fidelity_gate.verify_committed_print_inputs(
                    self.input_pin(blank, filled), temporary
                ),
                2,
            )

    def test_committed_print_input_hash_mismatch_refuses_the_gate(self):
        with tempfile.TemporaryDirectory() as temporary:
            blank = b"blank committed input"
            filled = b"filled committed input"
            self.write_committed_input_tree(temporary, blank + b" drift", filled)
            with self.assertRaisesRegex(RuntimeError, "committed blank print input"):
                run_fidelity_gate.verify_committed_print_inputs(
                    self.input_pin(blank, filled), temporary
                )

    def test_oracle_input_hash_mismatch_refuses_the_gate(self):
        with tempfile.TemporaryDirectory() as temporary:
            media, pin_path = self.make_direct_media(temporary)
            original_pin_path = run_fidelity_gate.PIN_PATH
            run_fidelity_gate.PIN_PATH = pin_path
            try:
                out = Path(temporary) / "out"
                out.mkdir()
                pin = json.loads(pin_path.read_text(encoding="utf-8"))
                pin["blank_print_inputs"]["blank.print-input.json"] = "0" * 64
                pin_path.write_text(json.dumps(pin), encoding="utf-8")
                with self.assertRaisesRegex(RuntimeError, "exact committed input"):
                    run_fidelity_gate.verify_oracle(media, out)
            finally:
                run_fidelity_gate.PIN_PATH = original_pin_path

    def test_oracle_artifact_without_input_hash_refuses_the_gate(self):
        with tempfile.TemporaryDirectory() as temporary:
            media, pin_path = self.make_direct_media(temporary)
            manifest_path = media / "blank-oracle" / "manifest.json"
            manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
            del manifest["artifacts"][0]["input_sha256"]
            encoded = json.dumps(manifest).encode()
            manifest_path.write_bytes(encoded)
            pin = json.loads(pin_path.read_text(encoding="utf-8"))
            pin["manifests"]["blank"]["sha256"] = sha256(encoded)
            pin_path.write_text(json.dumps(pin), encoding="utf-8")
            original_pin_path = run_fidelity_gate.PIN_PATH
            run_fidelity_gate.PIN_PATH = pin_path
            try:
                out = Path(temporary) / "out"
                out.mkdir()
                with self.assertRaisesRegex(RuntimeError, "does not pin its print input"):
                    run_fidelity_gate.verify_oracle(media, out)
            finally:
                run_fidelity_gate.PIN_PATH = original_pin_path

    def test_direct_media_still_requires_the_committed_manifest_hash(self):
        with tempfile.TemporaryDirectory() as temporary:
            media, pin_path = self.make_direct_media(temporary)
            original_pin_path = run_fidelity_gate.PIN_PATH
            run_fidelity_gate.PIN_PATH = pin_path
            try:
                out = Path(temporary) / "out"
                out.mkdir()
                _, result = run_fidelity_gate.verify_oracle(media, out)
                self.assertIsNone(result["commit_match"])
                self.assertEqual(result["files_checked"], 6)

                manifest = media / "blank-oracle" / "manifest.json"
                manifest.write_bytes(manifest.read_bytes() + b" ")
                with self.assertRaisesRegex(RuntimeError, "SHA-256"):
                    run_fidelity_gate.verify_oracle(media, out)
            finally:
                run_fidelity_gate.PIN_PATH = original_pin_path


if __name__ == "__main__":
    unittest.main()
