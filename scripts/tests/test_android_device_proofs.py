"""scripts/proof/android_device_proofs.py: device choice and proof-output safety."""
import importlib.util
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts" / "proof" / "android_device_proofs.py"
spec = importlib.util.spec_from_file_location("android_device_proofs", SCRIPT)
proof = importlib.util.module_from_spec(spec)
spec.loader.exec_module(proof)


class AndroidDeviceProofTest(unittest.TestCase):
    def test_the_serial_is_not_hard_coded_to_one_emulator(self):
        self.assertNotIn('SERIAL = "emulator-5554"', SCRIPT.read_text(encoding="utf-8"))

    def test_the_requested_serial_wins(self):
        self.assertEqual(proof.resolve_serial("adb", "emulator-5556", "emulator-5554\tdevice\n"), "emulator-5556")

    def test_the_single_online_device_is_used_without_a_hard_coded_name(self):
        devices = "List of devices attached\nR58M123\tdevice\nemulator-5554\toffline\n"
        self.assertEqual(proof.resolve_serial("adb", None, devices), "R58M123")

    def test_zero_or_several_online_devices_are_refused(self):
        with self.assertRaises(RuntimeError):
            proof.resolve_serial("adb", None, "List of devices attached\n")
        with self.assertRaises(RuntimeError):
            proof.resolve_serial("adb", None, "a\tdevice\nb\tdevice\n")

    def test_each_run_gets_a_fresh_output_folder_and_never_deletes_committed_proof(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            committed = base / "docs" / "proof" / "531" / "android"
            committed.mkdir(parents=True)
            sentinel = committed / "keep.txt"
            sentinel.write_text("committed", encoding="utf-8")
            first = proof.output_dirs(base, now=lambda: 1)
            second = proof.output_dirs(base, now=lambda: 2)
            self.assertNotEqual(first[0], second[0])
            self.assertTrue(sentinel.exists())
            self.assertNotIn(committed, first)
            self.assertNotIn(committed, second)


if __name__ == "__main__":
    unittest.main()
