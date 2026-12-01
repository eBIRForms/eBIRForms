"""#521: the rehearsal script refuses to run with an empty folder name."""
import subprocess
import unittest


class TestA2RehearsalRefusesEmptyFolders(unittest.TestCase):
    def run_script(self, *args):
        return subprocess.run(
            ["bash", "scripts/a2_old_release_restore.sh", *args],
            capture_output=True,
            text=True,
        )

    def test_empty_zips_folder_is_refused(self):
        result = self.run_script("v1.0.0", "", "/tmp/work")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("empty folder name refused", result.stderr)

    def test_missing_arguments_are_refused(self):
        result = self.run_script("v1.0.0")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("empty folder name refused", result.stderr)

    def test_empty_work_folder_is_refused(self):
        result = self.run_script("v1.0.0", "/tmp", "")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("empty folder name refused", result.stderr)


if __name__ == "__main__":
    unittest.main()
