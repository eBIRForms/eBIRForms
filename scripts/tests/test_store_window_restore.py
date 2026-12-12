"""scripts/store_window_restore.py: the window-size restore around a store-shots run."""
import importlib.util
import json
import os
import subprocess
import sys
import tempfile
import unittest
import unittest.mock
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
SPEC = importlib.util.spec_from_file_location("store_window_restore", ROOT / "scripts" / "store_window_restore.py")
SWR = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SWR)

KEY = "nsh.window:main"


class RoundTripTests(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.storage = Path(self.dir.name) / "storage.json"

    def tearDown(self):
        self.dir.cleanup()

    def write(self, obj):
        self.storage.write_text(json.dumps(obj), encoding="utf-8")

    def test_the_size_written_back_after_a_run_that_changed_it(self):
        self.write({KEY: '{"width":1200}', "other": "kept"})
        state = SWR.save(self.storage)
        self.write({KEY: '{"width":1600}', "other": "kept"})
        SWR.put_back(self.storage, state)
        result = json.loads(self.storage.read_text(encoding="utf-8"))
        self.assertEqual(result[KEY], '{"width":1200}')
        self.assertEqual(result["other"], "kept")

    def test_a_key_the_run_added_is_removed_when_there_was_none(self):
        self.write({"other": "kept"})
        state = SWR.save(self.storage)
        self.write({KEY: '{"width":1600}', "other": "kept"})
        SWR.put_back(self.storage, state)
        result = json.loads(self.storage.read_text(encoding="utf-8"))
        self.assertNotIn(KEY, result)
        self.assertEqual(result["other"], "kept")

    def test_no_storage_file_before_or_after_writes_nothing(self):
        state = SWR.save(self.storage)
        SWR.put_back(self.storage, state)
        self.assertFalse(self.storage.exists())

    def test_a_missing_file_before_the_run_keeps_only_the_run_other_keys(self):
        state = SWR.save(self.storage)
        self.write({KEY: '{"width":1600}', "fresh": "run"})
        SWR.put_back(self.storage, state)
        result = json.loads(self.storage.read_text(encoding="utf-8"))
        self.assertNotIn(KEY, result)
        self.assertEqual(result["fresh"], "run")


class WrapTests(unittest.TestCase):
    def test_wrap_restores_and_returns_the_commands_exit_code(self):
        with tempfile.TemporaryDirectory() as folder:
            storage = Path(folder) / "storage.json"
            storage.write_text(json.dumps({KEY: '{"width":1200}'}), encoding="utf-8")
            changer = (
                "import json,sys; "
                "p=sys.argv[1]; "
                "d=json.load(open(p)); "
                "d['nsh.window:main']=\"{width:1600}\"; "
                "open(p,'w').write(json.dumps(d)); "
                "sys.exit(7)"
            )
            code = SWR.wrap(storage, [sys.executable, "-c", changer, str(storage)])
            self.assertEqual(code, 7)
            result = json.loads(storage.read_text(encoding="utf-8"))
            self.assertEqual(result[KEY], '{"width":1200}')


class WindowsRoamingTests(unittest.TestCase):
    def test_windows_storage_resolves_under_roaming_appdata_and_the_wrapper_restores_it(self):
        with tempfile.TemporaryDirectory() as tmp:
            roaming = Path(tmp) / "roaming"
            local = Path(tmp) / "local"
            storage = roaming / "dev.goldcoders.bir" / "storage.json"
            storage.parent.mkdir(parents=True)
            storage.write_text(json.dumps({KEY: '{"width":1200}'}), encoding="utf-8")
            changer = (
                "import json,sys; "
                "p=sys.argv[1]; "
                "d=json.load(open(p)); "
                "d['nsh.window:main']='{width:1600}'; "
                "open(p,'w').write(json.dumps(d))"
            )
            with unittest.mock.patch.dict(os.environ, {"APPDATA": str(roaming), "LOCALAPPDATA": str(local)}):
                self.assertEqual(SWR.storage_path("windows"), storage)
                code = SWR.main(["wrap", "wrap", "windows", "--", sys.executable, "-c", changer, str(storage)])
            self.assertEqual(code, 0)
            result = json.loads(storage.read_text(encoding="utf-8"))
            self.assertEqual(result[KEY], '{"width":1200}')
            self.assertFalse((local / "dev.goldcoders.bir").exists())

    def test_windows_storage_is_none_without_roaming_appdata(self):
        with unittest.mock.patch.dict(os.environ, {}, clear=True):
            self.assertIsNone(SWR.storage_path("windows"))


if __name__ == "__main__":
    unittest.main()
