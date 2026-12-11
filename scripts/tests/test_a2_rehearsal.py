"""#521: the rehearsal script refuses to run with an empty folder name."""
import os
import subprocess
import sys
import unittest


class TestA2RehearsalRefusesEmptyFolders(unittest.TestCase):
    def run_script(self, *args):
        return subprocess.run(
            ["bash", "scripts/a2_old_release_restore.sh", *args],
            capture_output=True,
            text=True,
        )

    @unittest.skipIf(os.name == "nt", "the rehearsal script is a POSIX bash script")
    def test_empty_zips_folder_is_refused(self):
        result = self.run_script("v1.0.0", "", "/tmp/work")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("empty folder name refused", result.stderr)

    @unittest.skipIf(os.name == "nt", "the rehearsal script is a POSIX bash script")
    def test_missing_arguments_are_refused(self):
        result = self.run_script("v1.0.0")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("empty folder name refused", result.stderr)

    @unittest.skipIf(os.name == "nt", "the rehearsal script is a POSIX bash script")
    def test_empty_work_folder_is_refused(self):
        result = self.run_script("v1.0.0", "/tmp", "")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("empty folder name refused", result.stderr)

    def test_table_by_table_check_fails_when_one_table_differs(self):
        import os
        import sqlite3
        import tempfile

        with tempfile.TemporaryDirectory() as folder:
            pair = os.path.join(folder, "pair")
            os.mkdir(pair)
            for side, value in (("original", "before"), ("restored", "after")):
                db = sqlite3.connect(os.path.join(pair, f"{side}.db"))
                db.execute("create table example (value text)")
                db.execute("insert into example values (?)", (value,))
                db.commit()
                db.close()
            result = subprocess.run(
                [sys.executable, "scripts/a2_table_compare.py", pair],
                capture_output=True,
                text=True,
            )
            self.assertEqual(result.returncode, 1)
            self.assertIn("tables differ", result.stderr)
            self.assertIn("example", result.stderr)


if __name__ == "__main__":
    unittest.main()
