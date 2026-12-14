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
    def make_direct_media(self, root):
        media = Path(root) / "media"
        manifests = {}
        for kind, directory in (("blank", "blank-oracle"), ("filled", "filled-v2")):
            target = media / directory
            target.mkdir(parents=True)
            pdf = f"{kind} pdf bytes".encode()
            (target / f"{kind}.pdf").write_bytes(pdf)
            manifest = {
                "artifacts": [
                    {
                        "stem": kind,
                        "pdf_file": f"{kind}.pdf",
                        "pdf_sha256": sha256(pdf),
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
            "filled_print_inputs": {},
        }
        pin_path = Path(root) / "oracle-pin.json"
        pin_path.write_text(json.dumps(pin))
        return media, pin_path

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
                self.assertEqual(result["files_checked"], 4)

                manifest = media / "blank-oracle" / "manifest.json"
                manifest.write_bytes(manifest.read_bytes() + b" ")
                with self.assertRaisesRegex(RuntimeError, "SHA-256"):
                    run_fidelity_gate.verify_oracle(media, out)
            finally:
                run_fidelity_gate.PIN_PATH = original_pin_path


if __name__ == "__main__":
    unittest.main()
