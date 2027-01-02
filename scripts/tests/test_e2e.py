"""scripts/e2e: the end-to-end runner's pure parts, and one recipe run against a stand-in gpui-agent (no app, no device).

Fixtures: fixtures/e2e/snapshot-macos-1601c.json is a real `gpui-agent snapshot` of the app's macOS window (a 1601C
return, from try/money-box-agent-input at ed434e02, docs/proof/money-box-agent-input/calls/ui-expanded.json).
fixtures/e2e/snapshot-phone-2551q.json is written by hand in the strict adapter's shape (no phone snapshot was
recorded on a proof branch): it has the `system-keyboard` node a host with feature software_keyboard reports.
"""
import contextlib
import importlib.util
import io
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import textwrap
import types
import unittest
from pathlib import Path, PurePosixPath, PureWindowsPath
from types import SimpleNamespace
from unittest import mock

try:
    from shell_util import script_bash
except ModuleNotFoundError:
    from scripts.tests.shell_util import script_bash

ROOT = Path(__file__).resolve().parents[2]
E2E_MODULE_DIR = str(ROOT / "scripts" / "e2e")
if E2E_MODULE_DIR not in sys.path:
    sys.path.insert(0, E2E_MODULE_DIR)
SPEC = importlib.util.spec_from_file_location("e2e_runner", ROOT / "scripts" / "e2e" / "runner.py")
E2E = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(E2E)
import proof_checks  # noqa: E402
import wait_hints  # noqa: E402
REAL_MOCK_LAYOUT_IS_PROVEN = E2E.mock_layout_is_proven
FIXTURES = Path(__file__).resolve().parent / "fixtures" / "e2e"


def snapshot(name):
    return json.loads((FIXTURES / name).read_text(encoding="utf-8"))


def write(folder, name, text):
    path = Path(folder) / name
    path.write_text(textwrap.dedent(text).lstrip(), encoding="utf-8")
    return path


def suite_of(folder, recipes, params=None):
    path = write(folder, "s.json", json.dumps({"v": 1, "params": params or {}, "recipes": recipes}))
    return E2E.load_suite(str(path))


def clean_env(**updates):
    """The least environment a cleared run() test must keep: Windows finds a home from USERPROFILE or
    HOMEDRIVE/HOMEPATH, both Windows and POSIX need PATH for launch commands, and POSIX Path.home reads HOME."""
    env = {}
    for name in ("USERPROFILE", "HOMEDRIVE", "HOMEPATH", "SYSTEMROOT", "TEMP", "TMP", "PATH", "HOME"):
        if os.environ.get(name) is not None:
            env[name] = os.environ[name]
    env.update(updates)
    return env


class TinEvidenceTests(unittest.TestCase):
    def test_details_steps_log_only_a_tin_suffix_never_the_number(self):
        self.assertEqual(E2E.tin_log_label("000-222-333-00000"), "TIN ending 0000")
        self.assertEqual(E2E.tin_log_label("12"), "an unprinted TIN")
        self.assertNotIn("000-222-333-00000", E2E.tin_log_label("000-222-333-00000"))


class WindowsPortabilityTests(unittest.TestCase):
    """The run()-shaped tests must keep the home and shell variables Windows needs."""

    def test_no_run_test_clears_the_environment_to_empty(self):
        text = Path(__file__).read_text(encoding="utf-8")
        self.assertFalse(any(line.strip() == "@mock.patch.dict(os.environ, {}, clear=True)"
                             for line in text.splitlines()))

    def test_clean_env_keeps_the_windows_and_posix_home_variables(self):
        kept = {"USERPROFILE": "C:\\Users\\runner", "HOMEDRIVE": "C:", "HOMEPATH": "\\Users\\runner",
                "SYSTEMROOT": "C:\\Windows", "TEMP": "C:\\Temp", "TMP": "C:\\Temp", "PATH": "/bin",
                "HOME": str(Path(tempfile.gettempdir()).resolve() / "e2e-test-home")}
        with mock.patch.dict(os.environ, kept, clear=True):
            env = clean_env()
        for name, value in kept.items():
            with self.subTest(name=name):
                self.assertEqual(env.get(name), value)

    @unittest.skipUnless(os.name == "nt", "Path.home reads USERPROFILE only on Windows")
    def test_a_homeless_environment_with_userprofile_still_runs_the_database_path_body(self):
        windowsish = {"USERPROFILE": "C:\\Users\\runner", "HOMEDRIVE": "C:", "HOMEPATH": "\\Users\\runner",
                      "SYSTEMROOT": "C:\\Windows", "TEMP": "C:\\Temp", "TMP": "C:\\Temp", "PATH": os.defpath}
        with mock.patch.dict(os.environ, windowsish, clear=True):
            db, folder = E2E.default_database("macos", "20261128-010203", accounts="mock", unique="u")
        self.assertTrue(db.is_absolute())
        self.assertTrue(folder.is_absolute())
        self.assertNotIn("HOME", windowsish)

    def test_the_posix_process_group_test_is_skipped_where_killpg_does_not_exist(self):
        text = Path(__file__).read_text(encoding="utf-8")
        at = text.rindex("\n    def test_posix_stop_kills_a_process_group_that_survives_the_launcher")
        before = text[:at]
        self.assertIn('@unittest.skipUnless(os.name == "posix"', before[-200:])


class WaitHintTests(unittest.TestCase):
    def test_a_wait_id_named_as_a_settle_is_hinted_but_after_alone_is_not(self):
        for step_id in ("settle", "pause-for-sheet", "fade-done"):
            with self.subTest(id=step_id):
                self.assertTrue(wait_hints.wait_is_settle({"op": "wait", "id": step_id}))
        self.assertFalse(wait_hints.wait_is_settle({"op": "wait", "id": "after-print"}))

    def test_a_wait_before_an_action_assertion_or_capture_is_hinted(self):
        for op in ("press", "click", "shot", "screenshot", "type", "key", "set_value", "assert", "keybinding"):
            with self.subTest(op=op):
                self.assertTrue(wait_hints.wait_is_settle({"op": "wait", "id": "s1"}, {"op": op}))
        self.assertTrue(wait_hints.wait_is_settle({"op": "wait", "id": "s1"},
                                                  {"op": "wait_until", "screenshot": True}))

    def test_a_readiness_wait_is_not_hinted(self):
        self.assertFalse(wait_hints.wait_is_settle({"op": "wait", "id": "s1"}, {"op": "wait_until"}))
        self.assertFalse(wait_hints.wait_is_settle({"op": "wait_until", "id": "settle"}, {"op": "type"}))

    def test_wait_timeout_and_impossible_duration_fields_are_not_settle_intent(self):
        for step in ({"op": "wait", "ms": 500}, {"op": "wait", "timeout_ms": 500},
                     {"op": "wait", "seconds": 1},
                     {"op": "wait", "tokens": ["--timeout-ms", "500"]}):
            with self.subTest(step=step):
                self.assertFalse(wait_hints.wait_is_settle(step))

    def test_a_positional_wants_duration_is_settle_intent(self):
        self.assertTrue(wait_hints.wait_is_settle({"op": "wait", "id": "s3", "tokens": ["1500"]}))

    def test_a_wait_with_a_screenshot_or_needs_ordering_is_hinted(self):
        self.assertTrue(wait_hints.wait_is_settle({"op": "wait", "id": "s1", "screenshot": True}))
        steps = [{"op": "click", "id": "s1"}, {"op": "wait", "id": "s2", "needs": ["s1"]}]
        self.assertTrue(wait_hints.wait_is_settle(steps[1], steps=steps))
        steps = [{"op": "wait", "id": "s2"}, {"op": "click", "id": "s3", "needs": ["s2"]}]
        self.assertTrue(wait_hints.wait_is_settle(steps[0], steps=steps))

    def test_a_terminal_wait_can_chain_to_the_next_suite_entry(self):
        first = [{"op": "wait", "id": "ready"}]
        second = [{"op": "click", "id": "go"}]
        self.assertEqual(len(wait_hints.settle_waits(first, second)), 1)
        self.assertEqual(wait_hints.settle_waits(first, [{"op": "wait_until", "id": "ready"}]), [])

    def test_cross_entry_chains_follow_the_same_host_variant_not_sibling_variants(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "p1.json", json.dumps({"v": 1, "steps": [{"id": "go", "op": "click"}]}))
            write(folder, "d1.json", json.dumps({"v": 1, "steps": [{"id": "ready", "op": "wait"}]}))
            write(folder, "p2.json", json.dumps({"v": 1, "steps": [{"id": "go", "op": "click"}]}))
            write(folder, "d2.json", json.dumps({"v": 1, "steps": [{"id": "shown", "op": "wait_until"}]}))
            suite_path = write(folder, "s.json", json.dumps({"v": 1, "recipes": [
                {"name": "one", "phone": "p1.json", "desktop": "d1.json"},
                {"name": "two", "phone": "p2.json", "desktop": "d2.json"}]}))
            suite = E2E.load_suite(str(suite_path))
            scan = wait_hints.scan_suite(suite, E2E.recipe_steps)
            self.assertEqual(wait_hints.scan_recipes(scan, chain_entries=True), {})

            d2 = Path(folder) / "d2.json"
            d2.write_text(json.dumps({"v": 1, "steps": [{"id": "go", "op": "click"}]}), encoding="utf-8")
            scan = wait_hints.scan_suite(suite, E2E.recipe_steps)
            found = wait_hints.scan_recipes(scan, chain_entries=True)
            self.assertEqual([step["id"] for step in found[str((d2.parent / "d1.json").resolve())]], ["ready"])

    def test_wants_screenshot_flags_are_seen_on_the_wait_and_the_next_step(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "own.wants", "wait --screenshot\n")
            write(folder, "next.wants", "wait\nwait_until shown --timeout-ms 100 --screenshot\n")
            for name in ("own.wants", "next.wants"):
                with self.subTest(file=name):
                    suite = write(folder, "s.json", json.dumps({"v": 1, "recipes": [{"name": "waits", "file": name}]}))
                    out = io.StringIO()
                    with mock.patch.object(sys, "stdout", out):
                        self.assertEqual(E2E.check(str(suite), "missing-gpui-agent", verbose=True), 0)
                    self.assertIn(f"WARN  {name}: 1 settle-like `wait` step(s) (s1)", out.getvalue())

    def test_checking_one_suite_scans_only_the_files_it_names(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "used.json", json.dumps({"v": 1, "steps": [
                {"id": "hold", "op": "wait"}, {"id": "go", "op": "click", "target": "done"}]}))
            write(folder, "extra.json", json.dumps({"v": 1, "steps": [{"id": "settle", "op": "wait"}]}))
            suite = write(folder, "s.json", json.dumps({"v": 1, "recipes": [{"name": "used", "file": "used.json"}]}))
            out = io.StringIO()
            with mock.patch.object(sys, "stdout", out):
                self.assertEqual(E2E.check(str(suite), "missing-gpui-agent", verbose=True), 0)
            text = out.getvalue()
            self.assertIn("WARN  used.json: 1 settle-like `wait` step(s) (hold)", text)
            self.assertNotIn("extra.json", text)

    def test_wants_steps_are_numbered_in_verbose_wait_warnings(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "waits.wants", "wait\nclick done\n")
            suite = write(folder, "s.json", json.dumps({"v": 1, "recipes": [{"name": "waits", "file": "waits.wants"}]}))
            out = io.StringIO()
            with mock.patch.object(sys, "stdout", out):
                self.assertEqual(E2E.check(str(suite), "missing-gpui-agent", verbose=True), 0)
            self.assertIn("WARN  waits.wants: 1 settle-like `wait` step(s) (s1)", out.getvalue())

    def test_the_check_command_prints_one_summary_and_verbose_file_lines(self):
        recipe = {"v": 1, "name": "waits", "steps": [
            {"id": "s1", "op": "wait"},
            {"id": "s2", "op": "click", "target": "done"},
            {"id": "settle-print", "op": "wait"},
        ]}
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "waits.json", json.dumps(recipe))
            suite = write(folder, "s.json", json.dumps({"v": 1, "recipes": [{"name": "waits", "file": "waits.json"}]}))
            out = io.StringIO()
            with mock.patch.object(sys, "stdout", out):
                self.assertEqual(E2E.check(str(suite), "missing-gpui-agent"), 0)
            text = out.getvalue()
            self.assertEqual(text.count("settle-like `wait` step(s) in 1 recipe file(s)"), 1)
            self.assertIn(wait_hints.WAIT_HINT_TEXT, text)
            self.assertNotIn("WARN  waits.json:", text)

            out = io.StringIO()
            with mock.patch.object(sys, "stdout", out):
                self.assertEqual(E2E.check(str(suite), "missing-gpui-agent", verbose=True), 0)
            self.assertIn("WARN  waits.json: 2 settle-like `wait` step(s) (s1, settle-print)", out.getvalue())


class RunnerSiblingLoadTests(unittest.TestCase):
    def test_store_window_restore_loads_the_runner_without_a_sys_path_insert(self):
        code = textwrap.dedent(f"""
            import importlib.util
            from pathlib import Path
            path = Path({str(ROOT / 'scripts' / 'store_window_restore.py')!r})
            spec = importlib.util.spec_from_file_location('store_window_restore_isolated', path)
            module = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(module)
            assert module.RUNNER.ROOT == Path({str(ROOT)!r})
        """)
        env = dict(os.environ)
        env.pop("PYTHONPATH", None)
        done = subprocess.run([sys.executable, "-c", code], cwd="/", env=env,
                              capture_output=True, text=True, timeout=30)
        self.assertEqual(done.returncode, 0, done.stderr)


class ProofCaptureSizeTests(unittest.TestCase):
    @staticmethod
    def write_png(path, width, height):
        path.write_bytes(b"\x89PNG\r\n\x1a\n" + b"\x00\x00\x00\rIHDR" +
                         width.to_bytes(4, "big") + height.to_bytes(4, "big") + b"\x08\x06\x00\x00\x00" + b"0000")

    def test_a_wrong_print_capture_warns_in_a_normal_runner_result(self):
        class FakeDriver:
            def run(self, *args, timeout=600):
                if args and args[0] == "screenshot":
                    Path(args[args.index("--out") + 1]).write_bytes(b"\x89PNG")
                    return 0, "", ""
                return 1, "", "unexpected"

            def snapshot(self):
                return {"tree": {"nodes": []}}

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            recipe = write(root, "print.json", json.dumps({"v": 1, "steps": [
                {"id": "shot-print", "op": "screenshot", "target": "print-window", "path": "print.png"}]}))
            shot = root / "print-explicit.png"
            self.write_png(shot, 1150, 750)
            receipt = {"ok": True, "steps": [{"id": "shot-print", "ok": True, "result": {"path": str(shot)}}]}
            folder = root / "evidence"
            folder.mkdir()
            log = E2E.RunLog(root / "run.log", echo=False)
            result = E2E.finish_recipe(
                {"name": "print"}, {"name": "print"}, recipe, 0, "", "", receipt, None, 0,
                {"target": "macos", "form_factor": "desktop", "env": {"BIR_PRINT_PREVIEW_SIZE": "1440x900"},
                 "out": root},
                FakeDriver(), log, folder)
            self.assertEqual(result["status"], "pass")
            self.assertEqual(result["capture_warnings"][0]["step"], "shot-print")
            self.assertIn(str(shot), result["capture_warnings"][0]["warning"])
            self.assertIn("1150x750", result["capture_warnings"][0]["warning"])

    def test_a_passing_recipe_records_a_pathless_missing_capture(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            recipe = write(root, "shot.wants", "wait_until home --screenshot\n")
            receipt = {"ok": True, "steps": [{"id": "s1", "ok": True, "screenshot": {"ok": True}}]}
            folder = root / "evidence"
            folder.mkdir()
            log = E2E.RunLog(root / "run.log", echo=False)
            result = E2E.finish_recipe(
                {"name": "shot"}, {"name": "shot"}, recipe, 0, "", "", receipt, None, 0,
                {"target": "macos", "form_factor": "desktop", "env": {}, "out": root},
                None, log, folder)
            self.assertEqual(result["status"], "pass")
            self.assertEqual(result["capture_warnings"], [
                {"step": "s1", "capture": None, "warning": "capture is missing"}])

    def test_failing_and_known_gap_recipes_record_capture_warnings(self):
        class FakeDriver:
            def run(self, *args, timeout=600):
                if args and args[0] == "screenshot":
                    Path(args[args.index("--out") + 1]).write_bytes(b"\x89PNG")
                    return 0, "", ""
                return 1, "", "unexpected"

            def snapshot(self):
                return {"tree": {"nodes": []}}

        for entry, expected in (({"name": "shot"}, "fail"),
                                ({"name": "shot", "known_gap": {"desktop": "gap 1"}}, "known gap")):
            with self.subTest(expected=expected), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                recipe = write(root, "shot.wants", "wait_until home --screenshot\nclick missing\n")
                receipt = {"ok": False, "steps": [
                    {"id": "s1", "ok": True, "screenshot": {"ok": True}},
                    {"id": "s2", "ok": False, "error": "missing", "error_code": "host_error"}]}
                folder = root / "evidence"
                folder.mkdir()
                log = E2E.RunLog(root / "run.log", echo=False)
                result = E2E.finish_recipe(
                    {"name": "shot"}, entry, recipe, 1, "", "", receipt, None, 0,
                    {"target": "macos", "form_factor": "desktop", "env": {}, "out": root},
                    FakeDriver(), log, folder)
                self.assertEqual(result["status"], expected)
                self.assertEqual(result["capture_warnings"], [
                    {"step": "s1", "capture": None, "warning": "capture is missing"}])

    def test_a_flagged_capture_with_the_wrong_viewport_pixel_size_is_named(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            recipe = write(root, "shot.json", json.dumps({"v": 1, "steps": [
                {"id": "vp", "op": "viewport", "width": 1440, "height": 900},
                {"id": "shot-main", "op": "wait_until", "target": "home", "screenshot": True}]}))
            shot = root / "001-shot-main.png"
            self.write_png(shot, 1150, 750)
            receipt = {"steps": [{"id": "shot-main", "screenshot": {"path": str(shot)}}]}
            problems = proof_checks.capture_problems(recipe, receipt, {})
            self.assertEqual(len(problems), 1)
            self.assertEqual(problems[0]["step"], "shot-main")
            self.assertIn(str(shot), problems[0]["problem"])
            self.assertIn("1150x750", problems[0]["problem"])
            self.assertIn("1440x900", problems[0]["problem"])

    def test_high_dpi_integer_and_fractional_capture_scales_pass(self):
        for actual in ((1440, 900), (1800, 1125), (2160, 1350), (2520, 1575), (2880, 1800),
                       (3240, 2025), (3600, 2250), (4320, 2700)):
            with self.subTest(actual=actual):
                self.assertTrue(proof_checks.capture_size_matches(actual, (1440, 900)))
        self.assertFalse(proof_checks.capture_size_matches((1440, 970), (1440, 900), target="windows"))
        self.assertFalse(proof_checks.capture_size_matches((1440, 899), (1440, 900), target="windows"))
        self.assertFalse(proof_checks.capture_size_matches((1150, 750), (1440, 900), target="macos"))
        self.assertFalse(proof_checks.capture_size_matches((1601, 1000), (1280, 800), target="windows"))

    def test_fractional_products_round_to_pixels_but_one_point_errors_fail(self):
        self.assertTrue(proof_checks.capture_size_matches((488, 1055), (390, 844), scale=1.25))
        self.assertFalse(proof_checks.capture_size_matches((489, 1055), (390, 844), scale=1.25))
        self.assertEqual(proof_checks.measured_capture_scale((488, 1055), (390, 844)), 1.25)
        self.assertIsNone(proof_checks.measured_capture_scale((489, 1055), (390, 844)))
        for scale in proof_checks.SCALE_CANDIDATES:
            with self.subTest(scale=scale):
                correct = (round(100 * scale), round(100 * scale))
                one_point_wrong = (round(101 * scale), round(100 * scale))
                self.assertTrue(proof_checks.capture_size_matches(correct, (100, 100), scale=scale))
                self.assertFalse(proof_checks.capture_size_matches(one_point_wrong, (100, 100), scale=scale))

    def test_a_scaled_wrong_viewport_does_not_match_the_declared_viewport(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            recipe = write(root, "shot.json", json.dumps({"v": 1, "steps": [
                {"id": "vp", "op": "viewport", "width": 1280, "height": 800},
                {"id": "shot-main", "op": "wait_until", "target": "home", "screenshot": True}]}))
            shot = root / "001-shot-main.png"
            self.write_png(shot, 1600, 1000)
            receipt = {"steps": [
                {"id": "vp", "result": {"width": 1600, "height": 1000}},
                {"id": "shot-main", "screenshot": {"path": str(shot)}}]}
            problems = proof_checks.capture_problems(recipe, receipt, {}, target="windows")
            self.assertEqual(len(problems), 1)
            self.assertIn("1280x800", problems[0]["problem"])

    def test_the_declared_viewport_at_its_measured_fractional_scale_passes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            recipe = write(root, "shot.json", json.dumps({"v": 1, "steps": [
                {"id": "vp", "op": "viewport", "width": 1280, "height": 800},
                {"id": "shot-main", "op": "wait_until", "target": "home", "screenshot": True}]}))
            shot = root / "001-shot-main.png"
            self.write_png(shot, 1600, 1000)
            receipt = {"steps": [
                {"id": "vp", "result": {"width": 1280, "height": 800}},
                {"id": "shot-main", "screenshot": {"path": str(shot)}}]}
            self.assertEqual(proof_checks.capture_problems(recipe, receipt, {}, target="windows"), [])

    def test_viewport_results_cover_presets_floats_and_params(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            recipe = write(root, "shot.json", json.dumps({"v": 1, "steps": [
                {"id": "vp", "op": "viewport", "width": "$width", "height": "$height"},
                {"id": "shot-main", "op": "wait_until", "target": "home", "screenshot": True}]}))
            shot = root / "001-shot-main.png"
            self.write_png(shot, 2880, 1800)
            receipt = {"steps": [
                {"id": "vp", "result": {"width": 1440.0, "height": 900.0}},
                {"id": "shot-main", "screenshot": {"path": str(shot)}}]}
            self.assertEqual(proof_checks.capture_problems(recipe, receipt, {}, params={"width": 1440, "height": 900}), [])

    def test_viewport_presets_floats_and_params_are_not_ignored(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            cases = [
                ({"id": "vp", "op": "viewport", "preset": "desktop"}, None, (2880, 1800), {}),
                ({"id": "vp", "op": "viewport", "width": 1440.5, "height": 900.5}, None, (2881, 1801), {}),
                ({"id": "vp", "op": "viewport", "width": "$width", "height": "$height"}, None, (2880, 1800),
                 {"width": 1440, "height": 900}),
            ]
            for number, (viewport, result_size, pixels, params) in enumerate(cases, 1):
                with self.subTest(viewport=viewport):
                    recipe = write(root, f"shot{number}.json", json.dumps({"v": 1, "steps": [
                        viewport, {"id": "shot-main", "op": "wait_until", "target": "home", "screenshot": True}]}))
                    shot = root / f"001-shot-main-{number}.png"
                    self.write_png(shot, *pixels)
                    viewport_step = {"id": "vp", "result": {"width": result_size[0], "height": result_size[1]}} \
                        if result_size else {"id": "vp"}
                    receipt = {"steps": [viewport_step, {"id": "shot-main", "screenshot": {"path": str(shot)}}]}
                    self.assertEqual(proof_checks.capture_problems(recipe, receipt, {}, params=params), [])

    def test_any_print_window_capture_uses_the_print_size(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            recipe = write(root, "shot.json", json.dumps({"v": 1, "steps": [
                {"id": "vp", "op": "viewport", "width": 1200, "height": 800},
                {"id": "flagged", "op": "wait_until", "target": "print-window", "screenshot": True}]}))
            shot = root / "001-flagged.png"
            self.write_png(shot, 1200, 800)
            receipt = {"steps": [{"id": "flagged", "screenshot": {"path": str(shot)}}]}
            env = {"BIR_PRINT_PREVIEW_SIZE": "1440x900"}
            problems = proof_checks.capture_problems(recipe, receipt, env)
            self.assertEqual(len(problems), 1)
            self.assertIn("1440x900", problems[0]["problem"])

    def test_an_explicit_and_flagged_capture_uses_the_in_folder_png(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            recipe = write(root, "print.json", json.dumps({"v": 1, "steps": [
                {"id": "shot-print", "op": "screenshot", "target": "print-window", "path": "print.png",
                 "screenshot": True}]}))
            scratch = root / "scratch.png"
            evidence = root / "01-recipe" / "001-shot-print.png"
            evidence.parent.mkdir()
            self.write_png(scratch, 1, 1)
            self.write_png(evidence, 1440, 900)
            receipt = {"steps": [{"id": "shot-print", "result": {"path": str(scratch)},
                                  "screenshot": {"path": str(evidence), "ok": True}}]}
            self.assertEqual(proof_checks.capture_problems(
                recipe, receipt, {"BIR_PRINT_PREVIEW_SIZE": "1440x900"}), [])
            receipt = {"steps": [{"id": "shot-print", "result": {"path": str(scratch)},
                                  "screenshot": {"ok": True}}]}
            problems = proof_checks.capture_problems(recipe, receipt, {"BIR_PRINT_PREVIEW_SIZE": "1440x900"})
            self.assertEqual(len(problems), 1)
            self.assertEqual(problems[0]["problem"], "capture is missing")

    def test_a_non_dict_receipt_result_does_not_abort_the_capture_scan(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            recipe = write(root, "print.json", json.dumps({"v": 1, "steps": [
                {"id": "shot-print", "op": "screenshot", "target": "print-window", "path": "print.png"}]}))
            receipt = {"steps": [{"id": "shot-print", "result": "not a dict"}]}
            problems = proof_checks.capture_problems(recipe, receipt, {"BIR_PRINT_PREVIEW_SIZE": "1440x900"})
            self.assertEqual(len(problems), 1)
            self.assertEqual(problems[0]["problem"], "capture is missing")

    def test_an_empty_or_unreadable_capture_is_a_problem(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            recipe = write(root, "shot.json", json.dumps({"v": 1, "steps": [
                {"id": "vp", "op": "viewport", "width": 1440, "height": 900},
                {"id": "shot-main", "op": "wait_until", "target": "home", "screenshot": True}]}))
            shot = root / "001-shot-main.png"
            shot.write_bytes(b"")
            receipt = {"steps": [{"id": "shot-main", "screenshot": {"path": str(shot)}}]}
            problems = proof_checks.capture_problems(recipe, receipt, {})
            self.assertEqual(len(problems), 1)
            self.assertIn("unreadable", problems[0]["problem"])

    def test_a_non_string_capture_path_is_a_problem_not_an_abort(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            recipe = write(root, "shot.json", json.dumps({"v": 1, "steps": [
                {"id": "vp", "op": "viewport", "width": 1440, "height": 900},
                {"id": "shot-main", "op": "wait_until", "target": "home", "screenshot": True}]}))
            receipt = {"steps": [{"id": "shot-main", "screenshot": {"path": {"not": "a path"}}}]}
            problems = proof_checks.capture_problems(recipe, receipt, {})
            self.assertEqual(len(problems), 1)
            self.assertIn("missing, unreadable, or not a PNG", problems[0]["problem"])

    def test_android_capture_presence_is_checked_but_size_is_not(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            recipe = write(root, "shot.json", json.dumps({"v": 1, "steps": [
                {"id": "vp", "op": "viewport", "width": 1440, "height": 900},
                {"id": "shot-main", "op": "wait_until", "target": "home", "screenshot": True}]}))
            shot = root / "001-shot-main.png"
            shot.write_bytes(b"not a png")
            receipt = {"steps": [{"id": "shot-main", "screenshot": {"path": str(shot)}}]}
            problems = proof_checks.capture_problems(recipe, receipt, {}, target="android")
            self.assertEqual(len(problems), 1)
            self.assertIn("unreadable", problems[0]["problem"])
            receipt = {"steps": [{"id": "shot-main", "screenshot": {"ok": True}}]}
            problems = proof_checks.capture_problems(recipe, receipt, {}, target="android")
            self.assertEqual(len(problems), 1)
            self.assertEqual(problems[0]["problem"], "capture is missing")
            self.write_png(shot, 1, 1)
            receipt = {"steps": [{"id": "shot-main", "screenshot": {"path": str(shot)}}]}
            self.assertEqual(proof_checks.capture_problems(recipe, receipt, {}, target="android"), [])

    def test_no_launch_does_not_use_launch_env_print_size(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            recipe = write(root, "print.json", json.dumps({"v": 1, "steps": [
                {"id": "shot-print", "op": "screenshot", "target": "print-window", "path": "print.png"}]}))
            shot = root / "print.png"
            self.write_png(shot, 1150, 750)
            receipt = {"steps": [{"id": "shot-print", "result": {"path": str(shot)}}]}
            env = {"BIR_PRINT_PREVIEW_SIZE": "1440x900"}
            self.assertEqual(proof_checks.capture_problems(recipe, receipt, env, use_launch_env=False), [])
            self.assertEqual(len(proof_checks.capture_problems(recipe, receipt, env, use_launch_env=True)), 1)

    def test_an_explicit_wants_print_window_capture_is_checked(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            recipe = write(root, "shot.wants", "screenshot print.png --target print-window\n")
            shot = root / "print.png"
            self.write_png(shot, 1150, 750)
            receipt = {"steps": [{"id": "s1", "result": {"path": str(shot)}}]}
            problems = proof_checks.capture_problems(recipe, receipt, {"BIR_PRINT_PREVIEW_SIZE": "1440x900"})
            self.assertEqual(len(problems), 1)
            self.assertEqual(problems[0]["step"], "s1")

    def test_a_print_window_capture_at_a_supported_scale_passes_the_check(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            recipe = write(root, "print.json", json.dumps({"v": 1, "steps": [
                {"id": "shot-print", "op": "screenshot", "target": "print-window", "path": "print.png"}]}))
            shot = root / "print.png"
            self.write_png(shot, 2880, 1800)
            receipt = {"steps": [{"id": "shot-print", "result": {"path": str(shot)}}]}
            self.assertEqual(proof_checks.capture_problems(
                recipe, receipt, {"BIR_PRINT_PREVIEW_SIZE": "1440x900"}), [])

    def test_a_flagged_wants_print_window_capture_uses_the_print_size(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            recipe = write(root, "shot.wants", "wait_until print-window 5000 --screenshot\n")
            shot = root / "001-s1.png"
            self.write_png(shot, 1150, 750)
            receipt = {"steps": [{"id": "s1", "screenshot": {"path": str(shot)}}]}
            problems = proof_checks.capture_problems(recipe, receipt, {"BIR_PRINT_PREVIEW_SIZE": "1440x900"})
            self.assertEqual(len(problems), 1)
            self.assertIn("1440x900", problems[0]["problem"])

    def test_a_missing_wants_capture_warns_even_without_a_viewport_size(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            recipe = write(root, "shot.wants", "wait_until home --screenshot\n")
            receipt = {"steps": [{"id": "s1", "screenshot": {"ok": False}}]}
            problems = proof_checks.capture_problems(recipe, receipt, {})
            self.assertEqual(len(problems), 1)
            self.assertEqual(problems[0]["problem"], "capture is missing")

    def test_wants_lines_split_at_lf_like_the_runner(self):
        info = proof_checks.wants_step_info("wait_until home --screenshot\vwait_until other --screenshot\n")
        self.assertIn("s1", info)
        self.assertNotIn("s2", info)

    def test_a_print_window_without_a_declared_test_size_is_unchecked(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            recipe = write(root, "print.json", json.dumps({"v": 1, "steps": [
                {"id": "shot-print", "op": "screenshot", "target": "print-window", "path": "print.png"}]}))
            shot = root / "print.png"
            self.write_png(shot, 940, 1100)
            receipt = {"steps": [{"id": "shot-print", "result": {"path": str(shot)}}]}
            self.assertEqual(proof_checks.capture_problems(recipe, receipt, {}, target="windows"), [])


def without_keyboard_hide(data):
    data = dict(data)
    data["steps"] = [step for step in data["steps"]
                     if not (step.get("op") == "system" and step.get("action") == "keyboard_hide")]
    return data


def without_profile_picker_steps(data):
    # Steps driving the ZIP and RDO pickers of the open return (ids rdo*/zip*). The sign-up recipes differ by
    # platform by design: sign-up-android makes the taxpayer without ZIP and RDO (sheet options are not pressable
    # on Android) so the Android flow must pick them in the form; sign-up-linux, like every desktop, fills both in
    # the profile, the boxes come locked from the profile and the picker steps have no target. Linux therefore
    # cannot run them, and queue-desktop never had them.
    data = dict(data)
    data["steps"] = [step for step in data["steps"]
                     if not str(step.get("id", "")).startswith(("rdo", "zip"))]
    return data


def with_the_linux_scroll_to_item_15(data):
    # On a phone the Part II header stays at the top of the page while its items scroll under it. Android's shorter
    # scroll (i15t) leaves Item 15 in the open, below that header; Linux keeps the longer one.
    data = without_profile_picker_steps(data)
    data["steps"] = [{**step, "dy": 600} if step.get("id") == "i15t" else step for step in data["steps"]]
    return data


def assert_minus_keyboard_hide_equals(testcase, phone_file, copy_file, also_strip=None):
    folder = ROOT / "agent-recipes" / "e2e"
    phone = json.loads((folder / phone_file).read_text(encoding="utf-8"))
    copy = json.loads((folder / copy_file).read_text(encoding="utf-8"))
    expected = without_keyboard_hide(phone)
    if also_strip is not None:
        expected = also_strip(expected)
    testcase.assertEqual(expected["steps"], copy["steps"], copy_file)
    testcase.assertEqual({key: value for key, value in expected.items() if key != "name"},
                         {key: value for key, value in copy.items() if key != "name"}, copy_file)


class RealSuitesTests(unittest.TestCase):
    """The committed suites, structurally: every file a suite names exists and parses, whatever accounts mode the
    recipe is limited to. This is the quick lane's guard for the class of defect lock-linux.json carried: a file
    named by a suite that never landed, invisible because every recipe of the suite was another mode's."""

    def test_every_committed_suites_files_exist_and_parse(self):
        problems = []
        suites = E2E.suite_files()
        self.assertTrue(suites)
        for path in suites:
            suite = E2E.load_suite(str(path))
            for entry in suite["recipes"]:
                files = E2E.entry_files(entry)
                if not files and not entry.get("runner"):
                    problems.append(f"{path.name}: {entry.get('name')}: names no recipe file")
                for file in dict.fromkeys(files):
                    recipe = (suite["_dir"] / file).resolve()
                    if not recipe.is_file():
                        problems.append(f"{path.name}: {entry.get('name')}: {file} does not exist")
                        continue
                    try:
                        E2E.recipe_steps(recipe)
                    except E2E.SuiteError as error:
                        problems.append(f"{path.name}: {entry.get('name')}: {error}")
        self.assertEqual(problems, [])

    def test_a_recipe_with_a_linux_variant_in_one_suite_is_not_plain_desktop_in_another(self):
        """527-server-ended-positive failed 3 of 3 on narrow Linux: its sign-up row ran the desktop recipe
        while the gate suite wired sign-up-linux.wants for the same recipe name. Platform-bound suites (their
        names carry ios, android, windows, apple, store, probe, switcher or a device size) never run on Linux,
        so only the platform-neutral accounts-and-lock suites must wire every row the same way."""
        import collections
        platform_bound = ("ios", "android", "windows", "macos", "apple", "store", "probe", "switcher", "420", "hello")
        uses = collections.defaultdict(list)
        for path in E2E.suite_files():
            suite = E2E.load_suite(str(path))
            for entry in suite["recipes"]:
                if entry.get("runner") or not E2E.entry_files(entry):
                    continue
                uses[entry.get("name")].append((path.name, bool(entry.get("linux"))))
        problems = []
        for name, rows in sorted(uses.items()):
            if len(rows) < 2 or not any(linux for _, linux in rows):
                continue
            missing = [suite for suite, linux in rows
                       if not linux and not any(tag in suite.lower() for tag in platform_bound)]
            if missing:
                wired = [suite for suite, linux in rows if linux]
                problems.append(f"{name}: linux wired in {wired} but plain desktop in {missing}")
        self.assertEqual(problems, [])

    def test_check_suite_reports_a_missing_file_whatever_the_mode(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "here.wants", "wait_until frame\n")
            recipes = [{"name": "a", "file": "here.wants", "accounts": "mock"},
                       {"name": "b", "file": "missing.wants", "accounts": "mock"}]
            suite = suite_of(folder, recipes)
            for mode in ("bypass", "mock"):
                with self.subTest(mode=mode):
                    problems = "\n".join(E2E.check_suite(suite, accounts=mode))
                    self.assertIn("missing.wants does not exist", problems)

    def test_check_suite_reports_an_unparseable_file_whatever_the_mode(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "bad.json", "{not json")
            recipes = [{"name": "b", "file": "bad.json", "accounts": "test"}]
            suite = suite_of(folder, recipes)
            problems = "\n".join(E2E.check_suite(suite, accounts="bypass"))
            self.assertIn("bad.json", problems)

    def test_mock_seed_tins_validate_in_the_static_mode_too(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "here.wants", "wait_until frame\n")
            path = write(folder, "s.json", json.dumps({
                "v": 1,
                "mock_seed_tins": [["account-a@example.com", "000-222-333-00000", "AlphaServices"]],
                "recipes": [{"name": "a", "file": "here.wants", "accounts": "mock"}],
            }))
            suite = E2E.load_suite(str(path))
            self.assertEqual(E2E.check_suite(suite), [])

            bad = dict(suite)
            bad["mock_seed_tins"] = [["account-a@example.com", "000-222-333-00000", "Alpha Services"]]
            problems = "\n".join(E2E.check_suite(bad))
            self.assertIn('suite "mock_seed_tins" is a list', problems)

    def test_mock_filings_name_a_seeded_tin(self):
        seed = ["account-a@example.com", "000-222-333-00000"]
        entry = {"id": "f-1", "form": "2551Q", "period": "122026Q2", "state": "filed", "changed_at": 1}
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "here.wants", "wait_until frame\n")
            path = write(folder, "s.json", json.dumps({
                "v": 1,
                "mock_seed_tins": [seed + ["AlphaServices"]],
                "mock_filings": [seed + [entry]],
                "recipes": [{"name": "a", "file": "here.wants", "accounts": "mock"}],
            }))
            suite = E2E.load_suite(str(path))
            self.assertEqual(E2E.check_suite(suite), [])
            for filings in ([], [seed], [seed + ["text"]], [["account-b@example.com", seed[1], entry]]):
                problems = "\n".join(E2E.check_suite({**suite, "mock_filings": filings}))
                self.assertIn('suite "mock_filings" is a list', problems, filings)

    def test_mock_approve_added_tins_validates_as_true_only(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "here.wants", "wait_until frame\n")
            path = write(folder, "s.json", json.dumps({
                "v": 1,
                "mock_approve_added_tins": True,
                "recipes": [{"name": "a", "file": "here.wants", "accounts": "mock"}],
            }))
            suite = E2E.load_suite(str(path))
            self.assertEqual(E2E.check_suite(suite), [])
            bad = dict(suite, mock_approve_added_tins=False)
            problems = "\n".join(E2E.check_suite(bad))
            self.assertIn('suite "mock_approve_added_tins" is true when present', problems)

    def test_mock_returns_online_validates_as_true_only(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "here.wants", "wait_until frame\n")
            path = write(folder, "s.json", json.dumps({
                "v": 1,
                "mock_returns_online": True,
                "recipes": [{"name": "a", "file": "here.wants", "accounts": "mock"}],
            }))
            suite = E2E.load_suite(str(path))
            self.assertEqual(E2E.check_suite(suite), [])
            problems = "\n".join(E2E.check_suite(dict(suite, mock_returns_online=False)))
            self.assertIn('suite "mock_returns_online" is true when present', problems)


class VersionTests(unittest.TestCase):
    def test_versions_compare_as_numbers(self):
        self.assertTrue(E2E.version_at_least("0.4.10", "0.4.9"))
        self.assertTrue(E2E.version_at_least("0.4.1", "0.4.1"))
        self.assertFalse(E2E.version_at_least("0.4.0", "0.4.1"))
        self.assertFalse(E2E.version_at_least(None, "0.4.1"))
        self.assertFalse(E2E.version_at_least("main", "0.4.1"))

    def test_installed_version_comes_from_the_override_without_running_the_cli(self):
        calls = []

        def run(*args, **kwargs):
            calls.append(args)
            raise AssertionError("the override must answer first")

        self.assertEqual(
            E2E.installed_cli_version(
                "missing-gpui-agent",
                env={"E2E_GPUI_AGENT_CLI_VERSION": "v0.4.1"},
                run=run,
            ),
            "0.4.1",
        )
        self.assertEqual(calls, [])

    @unittest.skipUnless(os.name == "posix", "the stand-in CLI is a POSIX script")
    def test_installed_version_comes_from_the_binary_not_cargos_list(self):
        with tempfile.TemporaryDirectory() as folder:
            fake = Path(folder) / "gpui-agent"
            fake.write_text(
                f"#!{sys.executable}\n"
                "import sys\n"
                "if sys.argv[1:] == ['--version']:\n"
                "    print('gpui-agent-cli 0.5.0')\n",
                encoding="utf-8",
            )
            fake.chmod(fake.stat().st_mode | stat.S_IEXEC)
            calls = []

            def run(args, **kwargs):
                calls.append(args)
                if args[:3] == ["cargo", "install", "--list"]:
                    class Listed:
                        stdout = "gpui-agent-cli v0.4.1:\n    gpui-agent\n"
                        returncode = 0
                    return Listed()
                return subprocess.run(args, **kwargs)

            self.assertEqual(E2E.installed_cli_version(str(fake), env={}, run=run), "0.5.0")
            self.assertEqual(calls, [[str(fake), "--version"]])

    def test_a_missing_binary_is_unknown_and_refuses_needs_cli(self):
        with tempfile.TemporaryDirectory() as folder:
            missing = str(Path(folder) / "gpui-agent")
            version = E2E.installed_cli_version(missing, env={})
        self.assertEqual(version, "unknown")
        self.assertFalse(E2E.version_at_least(version, "0.5.0"))


class RecipeReadingTests(unittest.TestCase):
    def test_wants_steps_keep_quoted_text_and_drop_flags(self):
        with tempfile.TemporaryDirectory() as folder:
            path = write(folder, "r.wants", """
                # a comment with $not_a_param
                click new-tp-save --screenshot
                type new-tp-name "Juan Dela Cruz" --key-delay-ms 80
                wait_until tp-taxpayer-save --absent --timeout-ms 5000
                assert context-pill name="Tax profile: $name"
                invoke profile.list
            """)
            steps = E2E.recipe_steps(path)
            self.assertEqual([s["op"] for s in steps], ["click", "type", "wait_until", "assert", "invoke"])
            self.assertEqual(steps[1]["target"], "new-tp-name")
            self.assertEqual(steps[1]["text"], "Juan Dela Cruz")
            self.assertEqual(steps[1]["key_delay_ms"], "80")
            self.assertEqual(steps[2]["target"], "tp-taxpayer-save")
            self.assertEqual(steps[4]["name"], "profile.list")
            self.assertEqual(E2E.placeholders(path), {"name"})

    def test_json_steps_and_params(self):
        steps = E2E.recipe_steps(ROOT / "agent-recipes" / "e2e" / "money-boxes-paced.json")
        typed = [s for s in steps if s["op"] == "type"]
        self.assertTrue(typed and all(s["key_delay_ms"] == 80 for s in typed))
        self.assertEqual(E2E.placeholders(ROOT / "agent-recipes" / "e2e" / "money-boxes-paced.json"),
                         {"prior", "amount", "amount_shown"})

    def test_json_placeholders_scan_only_where_the_cli_substitutes(self):
        recipe = {
            "v": 1,
            "name": "$recipe_name",
            "description": "$recipe_description",
            "params": [
                {"name": "used", "description": "$param_description", "pattern": "$param_pattern",
                 "default": "$param_default"},
                "dy", "max_steps",
            ],
            "steps": [
                {"id": "$step_id", "needs": ["$need"], "op": "click", "target": "$used",
                 "screenshot": "$flag"},
                {"id": "node", "op": "click", "target": "$table.node"},
                {"id": "invoke", "op": "invoke", "name": "$invoke_name",
                 "args": {"outer": ["$invoke_arg"]}},
                {"id": "system", "op": "system", "action": "keyboard_hide", "value": "$system_value"},
                {"id": "scroll", "op": "scroll_until", "target": "$scroll_target", "until": "$until_text",
                 "dy": "$dy", "max_steps": "$max_steps"},
            ],
        }
        with tempfile.TemporaryDirectory() as folder:
            path = write(folder, "params.json", json.dumps(recipe))
            self.assertEqual(E2E.placeholders(path), {
                "used", "invoke_name", "invoke_arg", "system_value", "scroll_target", "until_text", "dy",
                "max_steps",
            })

    def test_json_slices_keep_a_typed_param_only_where_the_slice_uses_it(self):
        typed = {"name": "table", "type": "string", "pattern": "^fp-table-"}
        recipe = {"v": 1, "name": "late-json", "params": [typed, "unused"], "steps": [
            {"id": "expand", "op": "click", "target": "expose-table"},
            {"id": "add", "op": "click", "target": "$table-add"},
        ]}
        with tempfile.TemporaryDirectory() as folder:
            path = write(folder, "late.json", json.dumps(recipe))
            parts = E2E.write_recipe_slices(path, [1], folder)
            first = json.loads(parts[0]["path"].read_text(encoding="utf-8"))
            second = json.loads(parts[1]["path"].read_text(encoding="utf-8"))
            self.assertEqual(first["params"], [])
            self.assertEqual(second["params"], [typed])

    def test_a_step_node_reference_is_no_param_and_keeps_its_step_in_the_same_slice(self):
        # gpui-agent 0.5.0: `$<step>.node` names the node a scroll_until step matched; the runner neither asks for
        # it as a param nor cuts a recipe between the step and its user.
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "find.json"
            path.write_text(json.dumps({"name": "find", "params": ["row"], "steps": [
                {"id": "find", "op": "scroll_until", "target": "list", "until": "$row", "dy": 200},
                {"id": "hold", "op": "long_press", "target": "${find}.node"},
                {"id": "press", "op": "click", "target": "$find.node"},
            ]}), encoding="utf-8")
            self.assertEqual(E2E.placeholders(path), {"row"})
            self.assertEqual(E2E.recipe_step_params(path), [{"row"}, set(), set()])
            steps, ids = E2E.recipe_steps(path), E2E.step_ids(path)
            self.assertEqual(E2E.needs_edges_cut(steps, ids, 1), [("find", "hold"), ("find", "press")])
            self.assertEqual(E2E.needs_edges_cut(steps, ids, 2), [("find", "press")])

    def test_bind_keeps_a_doubled_dollar_literal(self):
        self.assertEqual(E2E.bind("$table-add", {"table": "fp-table-x"}), "fp-table-x-add")
        self.assertEqual(E2E.bind("${a}b $$5 $missing", {"a": "A"}), "Ab $5 $missing")


class SafetyTests(unittest.TestCase):
    def test_send_steps_are_presses_on_queue_send_submit_or_file_and_send_invokes(self):
        send = [{"op": "click", "target": "fp-queue"}, {"op": "click", "target": "queue-continue"},
                {"op": "press", "target": "Submit"}, {"op": "click", "target": "File return"},
                {"op": "invoke", "name": "filing.send"}, {"op": "click", "target": "$button"}]
        for step in send:
            self.assertTrue(E2E.is_send_step(step, {"button": "fp-send"}), step)
        for step in [{"op": "click", "target": "tab-filings"}, {"op": "click", "target": "nav-filings"},
                     {"op": "click", "target": "setup-pin-submit"},
                     {"op": "click", "target": "tp-profile-years"}, {"op": "wait_until", "target": "fp-cancel-queue"},
                     {"op": "type", "target": "fp-frm2551Qv2018:txt15", "text": "1"},
                     {"op": "invoke", "name": "profile.save"}]:
            self.assertFalse(E2E.is_send_step(step), step)

    def test_secret_boxes_are_never_typed_into(self):
        for target in ("login-password", "pin-input", "settings-passcode", "agent-token", "$box"):
            self.assertTrue(E2E.is_secret_entry({"op": "type", "target": target}, {"box": "pin-new"}), target)
        self.assertTrue(E2E.is_secret_entry({"op": "paste", "target": "secret-key"}))
        self.assertFalse(E2E.is_secret_entry({"op": "click", "target": "pin-input"}))
        self.assertFalse(E2E.is_secret_entry({"op": "type", "target": "new-tp-name"}))

    def test_mock_device_pin_fixtures_are_allowed_only_on_their_test_controls(self):
        params = {"pin": "1234", "client_pin": "4321"}
        for target in ("set-pin-first", "set-pin-again", "settings-pin-cells", "settings-client-pin-cells",
                       "settings-client-pin-owner-cells", "owner-lock-pin", "auth-tp-pin"):
            step = {"op": "type", "target": target, "text": "$pin"}
            self.assertFalse(E2E.is_secret_entry(step, params, accounts="mock"), target)
            self.assertTrue(E2E.is_secret_entry(step, params, accounts="bypass"), target)
        step = {"op": "type", "target": "owner-lock-pin", "text": "1234"}
        self.assertTrue(E2E.is_secret_entry(step, params, accounts="mock"))
        step = {"op": "type", "target": "new-tp-pin", "text": "$pin"}
        self.assertTrue(E2E.is_secret_entry(step, params, accounts="mock"))

    def test_mock_device_wrong_owner_pin_is_allowed_only_in_the_client_row_gate(self):
        params = {"pin": "1234", "client_pin": "4321", "wrong_owner_pin": "9753"}
        step = {"op": "type", "target": "settings-client-pin-owner-cells", "text": "$wrong_owner_pin"}
        self.assertFalse(E2E.is_secret_entry(step, params, accounts="mock"))
        self.assertTrue(E2E.is_secret_entry(step, params, accounts="bypass"))
        for target in ("settings-client-pin-cells", "owner-lock-pin", "auth-tp-pin"):
            with self.subTest(target=target):
                self.assertTrue(E2E.is_secret_entry({**step, "target": target}, params, accounts="mock"))
        for text in ("9753", "${wrong_owner_pin}x", ""):
            with self.subTest(text=text):
                self.assertTrue(E2E.is_secret_entry({**step, "text": text}, params, accounts="mock"))
        wrong = dict(params)
        wrong["wrong_owner_pin"] = "12345"
        self.assertTrue(E2E.is_secret_entry(step, wrong, accounts="mock"))

    def test_the_mock_pin_fixture_exempts_only_its_own_target_item(self):
        params = {"pin": "1234"}
        step = {"op": "type", "target": "owner-lock-pin", "text": "$pin",
                "words": ["login-password", "owner-lock-pin"]}
        self.assertTrue(E2E.is_secret_entry(step, params, accounts="mock"))

    def test_the_never_admitted_probe_error_carries_the_probe_own_words(self):
        # #751: the probe's error text must survive into the refusal, not be dropped with the report.
        source = open(E2E.__file__, encoding="utf-8").read() if hasattr(E2E, "__file__") else ""
        self.assertIn("probe_reply, probe_error = env_guard_probe(data)", source)
        self.assertIn('detail = f": {probe_error}" if probe_error else ""', source)

    def test_the_android_bypass_dev_env_carries_the_bypass_to_the_app(self):
        text = E2E.android_bypass_dev_env("127.0.0.1:17421")
        settings = dict(line.split("=", 1) for line in text.strip().splitlines())
        self.assertEqual(settings.get("BIR_AUTH_BYPASS"), "1")
        self.assertEqual(settings.get("EBIR_TEST_ENV"), "1")
        self.assertEqual(settings.get("BIR_SFTP_DRY_RUN"), "1")
        self.assertEqual(settings.get("BUWIZ_NO_KEYCHAIN"), "1")
        self.assertNotIn("BUWIZ_SERVER_URL", settings, "a bypass run names no account server")
        self.assertNotIn("BUWIZ_ACCOUNT_URL", settings)

    def test_a_mock_run_types_the_owner_pin_fixture_into_the_lock_page_box(self):
        params = E2E.mock_account_params()
        pin = {"op": "type", "target": "owner-lock-pin", "text": "$owner_pin"}
        self.assertFalse(E2E.is_secret_entry(pin, params, accounts="mock"))
        self.assertTrue(E2E.is_secret_entry(pin, params), "bypass mode still refuses the PIN box")
        self.assertTrue(E2E.is_secret_entry(pin, params, accounts="bypass"))
        self.assertTrue(E2E.is_secret_entry({"op": "type", "target": "owner-lock-pin", "text": "1234"}, params, accounts="mock"))
        self.assertTrue(E2E.is_secret_entry({"op": "type", "target": "login-password", "text": "$owner_pin"}, params, accounts="mock"))
        self.assertTrue(E2E.is_secret_entry({"op": "paste", "target": "owner-lock-pin", "text": "$owner_pin"}, params, accounts="mock"))
        wrong = dict(params)
        wrong["owner_pin"] = "0000"
        self.assertTrue(E2E.is_secret_entry(pin, wrong, accounts="mock"))

    def test_a_send_needs_the_dry_run_test_environment(self):
        self.assertTrue(E2E.send_env_ok({"EBIR_TEST_ENV": "1", "BIR_SFTP_DRY_RUN": "1"}))
        self.assertFalse(E2E.send_env_ok({"EBIR_TEST_ENV": "1"}))
        self.assertFalse(E2E.send_env_ok({"BIR_SFTP_DRY_RUN": "1"}))
        self.assertFalse(E2E.send_env_ok({"EBIR_TEST_ENV": "1", "BIR_SFTP_DRY_RUN": "1", "BIR_SFTP_LIVE": "1"}))

    def test_plan_skips_a_send_recipe_without_allow_send_and_refuses_a_bad_environment(self):
        entry = {"name": "queue", "file": "queue.wants", "send": True}
        context = {"target": "macos", "form_factor": "desktop", "features": [], "cli_version": "0.4.0",
                   "allow_send": False, "env": {"EBIR_TEST_ENV": "1", "BIR_SFTP_DRY_RUN": "1"}}
        self.assertEqual(E2E.plan_entry(entry, {}, context),
                         (None, "needs --allow-send", "skipped (needs --allow-send)"))
        context["allow_send"] = True
        # The app must say it runs on a test database.
        self.assertEqual(E2E.plan_entry(entry, {}, context)[2], "refused")
        context["database"] = "real"
        self.assertEqual(E2E.plan_entry(entry, {}, context)[2], "refused")
        context["database"] = "test"
        self.assertEqual(E2E.plan_entry(entry, {}, context), ("queue.wants", None, None))
        context["env"] = {"EBIR_TEST_ENV": "1"}
        self.assertEqual(E2E.plan_entry(entry, {}, context)[2], "refused")

    def test_keys_code_boxes_and_camel_case_ids_are_caught(self):
        for step in [{"op": "key", "target": "auth-tp-pin", "words": ["auth-tp-pin", "1"]},
                     {"op": "type", "target": "gate-code-boxes"}, {"op": "type", "target": "auth-tp-totp"},
                     {"op": "set_value", "target": "settings-totp-cells"},
                     {"op": "type", "target": "setup-change-code-cells"}, {"op": "type", "target": "loginPassword"},
                     {"op": "type", "target": "x", "words": ["x", "--id", "otp-box"]},
                     {"op": "click", "target": "system-keyboard-key-1"}]:
            self.assertTrue(E2E.is_secret_entry(step), step)
        for step in [{"op": "type", "target": "new-tp-zip_code-search"}, {"op": "type", "target": "fp-frm1601FQ:txtAtcCode1"},
                     {"op": "type", "target": "fp-frm2551Qv2018:txt15", "text": "my pin"}]:
            self.assertFalse(E2E.is_secret_entry(step), step)
        self.assertTrue(E2E.is_send_step({"op": "click", "target": "fpQueue"}))
        self.assertTrue(E2E.is_send_step({"op": "click", "target": "x", "words": ["x", "--id", "form-submit"]}))

    def test_secret_words_inside_a_word_nested_targets_and_recovery_keys(self):
        for step in ({"op": "type", "target": "setup-change-newpin-cells"},
                     {"op": "type", "target": "settings-confirmPin"}, {"op": "type", "target": "auth-recovery"},
                     {"op": "type", "target": {"id": "auth-tp-pin"}}, {"op": "type", "target": "adminotp-box"}):
            self.assertTrue(E2E.is_secret_entry(step), step)
        for target in ("new-tp-zip_code-search", "tp-sec-branch-edit", "fp-frm1601FQ:txtAtcCode1", "spinner-box"):
            self.assertFalse(E2E.is_secret_entry({"op": "type", "target": target}), target)

    def test_a_resolved_id_is_checked_by_what_its_node_says(self):
        step = {"op": "type", "target": "$box"}
        params = {"box": "n42"}
        self.assertFalse(E2E.is_secret_entry(step, params))
        self.assertTrue(E2E.is_secret_entry(step, params, {"n42": "n42 Enter your PIN textbox"}))
        # A selector that holds the resolved id among other words.
        self.assertTrue(E2E.is_secret_entry({"op": "type", "target": "view:$box"}, params,
                                            {"n42": "n42 Enter your PIN textbox"}))
        with tempfile.TemporaryDirectory() as folder:
            path = write(folder, "r.wants", "type $box 1234\n")
            problems = E2E.step_problems(E2E.recipe_steps(path), params, "r.wants", {},
                                         {"n42": "n42 Authenticator code textbox"})
        self.assertEqual(len(problems), 1, problems)
        self.assertFalse(E2E.is_secret_text("Postal code"))
        self.assertTrue(E2E.is_secret_text("6-digit code"))

    def test_sign_in_presses_need_a_marked_recipe_and_the_local_mock(self):
        for target in ("gate-continue", "gate-resend", "signInContinue", "sign-in-continue", "auth-verify"):
            self.assertTrue(E2E.is_sign_in_step({"op": "click", "target": target}), target)
        for target in ("queue-continue", "removal-continue", "account-row"):
            self.assertFalse(E2E.is_sign_in_step({"op": "click", "target": target}), target)
        self.assertTrue(E2E.is_sign_in_step({"op": "click", "target": "auth-owner-pin-return"}))
        # Every action on a sign-in screen: Enter in the email box sends the code.
        for step in ({"op": "key", "target": "gate-email", "words": ["gate-email", "Enter"]},
                     {"op": "type", "target": "gate-email", "text": "a@example.com"},
                     {"op": "click", "target": "gate-change-email"}):
            self.assertTrue(E2E.is_sign_in_step(step), step)
        for step in ({"op": "wait_until", "target": "gate-email"}, {"op": "assert", "target": "gate-code-boxes"}):
            self.assertFalse(E2E.is_sign_in_step(step), step)
        entry = {"name": "s", "file": "s.wants", "sign_in": True}
        base = {"target": "macos", "form_factor": "desktop", "features": [], "cli_version": "0.4.1",
                "allow_send": False}
        self.assertEqual(E2E.plan_entry(entry, {}, {**base, "launched": False, "env": {}})[2], "refused")
        self.assertEqual(E2E.plan_entry(entry, {}, {**base, "launched": True,
                                                   "env": {"BUWIZ_SERVER_URL": "https://api.buwiz.com"}})[2], "refused")
        self.assertIsNone(E2E.plan_entry(entry, {}, {**base, "launched": True,
                                                    "env": {"BUWIZ_SERVER_URL": "http://localhost:3008"}})[2])
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "s.wants", "type gate-email a@example.com\nclick gate-continue\n")
            suite = suite_of(folder, [{"name": "s", "file": "s.wants"}])
            self.assertIn("sign-in screen", "\n".join(E2E.check_suite(suite)))

    def test_sign_in_recipes_are_limited_to_sign_in_and_setup_nodes(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "good.wants", """
                click gate-continue
                type gate-email a@example.com
                key gate-email Enter
                wait_until --timeout-ms 100 gate-code-boxes
                assert setup-root
                scroll setup-helpdesk
            """)
            suite = suite_of(folder, [{"name": "sign-in", "file": "good.wants", "sign_in": True}])
            self.assertEqual(E2E.check_suite(suite), [])

            for number, line in enumerate((
                    "click home",
                    "assert fp-queue",
                    "invoke nav.go",
                    "set_value setup-name x",
            ), 1):
                with self.subTest(line=line):
                    write(folder, f"bad{number}.wants", line + "\n")
                    suite = suite_of(folder, [{"name": "sign-in", "file": f"bad{number}.wants", "sign_in": True}])
                    problems = "\n".join(E2E.check_suite(suite))
                    self.assertIn("sign_in recipes may use only", problems)

    def test_observe_recipes_only_frame_and_read_before_sign_in(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "shot.wants", "wait_until gate-start --timeout-ms 100 --screenshot\n")
            suite = suite_of(folder, [{"name": "shot", "file": "shot.wants", "observe": True}])
            self.assertEqual(E2E.check_suite(suite), [])

            write(folder, "write.wants", "click gate-continue\n")
            suite = suite_of(folder, [{"name": "shot", "file": "write.wants", "observe": True}])
            self.assertIn("observe recipes may use only", "\n".join(E2E.check_suite(suite)))

            suite = suite_of(folder, [{"name": "shot", "file": "shot.wants", "observe": True, "sign_in": True}])
            self.assertIn("observe and sign_in are mutually exclusive", "\n".join(E2E.check_suite(suite)))

    def test_a_sign_in_recipe_target_param_is_checked_in_both_directions(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "param.wants", "click $target\n")
            for target, allowed in (("gate-continue", True), ("fp-queue", False)):
                with self.subTest(target=target):
                    suite = suite_of(folder, [{"name": "sign-in", "file": "param.wants", "sign_in": True}],
                                     params={"target": target})
                    problems = "\n".join(E2E.check_suite(suite))
                    self.assertEqual("sign_in recipes may use only" not in problems, allowed, problems)

    def test_a_nested_sign_in_recipe_target_is_checked(self):
        step = {"op": "click", "target": {"id": "fp-queue"}}
        self.assertIn("fp-queue", E2E.sign_in_recipe_problem(step, {}))
        step = {"op": "click", "target": {"id": "gate-continue"}}
        self.assertIsNone(E2E.sign_in_recipe_problem(step, {}))

    def test_client_sign_in_submit_and_android_keyboard_hide_are_boundary_safe(self):
        submit = {"op": "click", "target": "auth-submit"}
        self.assertIsNone(E2E.sign_in_recipe_problem(submit, {}))
        self.assertFalse(E2E.is_send_step(submit, {}))
        hide = {"op": "system", "action": "keyboard_hide"}
        self.assertIsNone(E2E.sign_in_recipe_problem(hide, {}))
        show = {"op": "system", "action": "keyboard_show"}
        self.assertIsNotNone(E2E.sign_in_recipe_problem(show, {}))

    def test_the_launch_environment_has_no_live_settings(self):
        env = E2E.launch_env({"BIR_SFTP_HOST": "sftp.example", "BIR_SFTP_PASSWORD": "pw", "BIR_SFTP_LIVE": "1",
                              "BIR_RELAY_URL": "https://relay.example", "BUWIZ_RELAY_SEND": "1",
                              "BUWIZ_SERVER_URL": "https://api.buwiz.com", "BUWIZ_ACCOUNT_URL": "http://127.0.0.1:3008",
                              "PATH": "/bin"}, "tok", "127.0.0.1:1")
        for name in E2E.LIVE_SEND_VARS + ("BUWIZ_SERVER_URL",):
            self.assertNotIn(name, env)
        self.assertEqual(env["BUWIZ_ACCOUNT_URL"], "http://127.0.0.1:3008")
        self.assertTrue(E2E.send_env_ok(env))
        self.assertEqual((env["GPUI_AGENT_TOKEN"], env["PATH"]), ("tok", "/bin"))

    def test_the_launch_environment_names_every_guarded_key_for_dotenv(self):
        env = E2E.launch_env({"BIR_DOTENV_SKIP": "SENTINEL_CALLER_KEY",
                              "BIR_SFTP_HOST": "sftp.invalid", "BIR_SFTP_LIVE": "1"}, "tok", "127.0.0.1:1")
        skipped = E2E.dotenv_skip_keys(env[E2E.DOTENV_SKIP])
        self.assertIn("SENTINEL_CALLER_KEY", skipped)
        for name in ("BIR_AUTH_BYPASS", "BIR_SFTP_LIVE", "BIR_SFTP_HOST", "BIR_SFTP_PASSWORD", "BIR_RELAY_URL",
                     "BUWIZ_RELAY_SEND", "BUWIZ_SERVER_URL", "BUWIZ_ACCOUNT_URL", "BIR_DATABASE_PATH",
                     "EBIR_TEST_ENV", "BIR_SFTP_DRY_RUN", "BUWIZ_NO_KEYCHAIN"):
            self.assertIn(name, skipped)
        self.assertNotIn("BIR_SFTP_HOST", env)
        self.assertNotIn("BIR_SFTP_LIVE", env)

    def test_a_suite_launch_env_is_allowlisted_and_dotenv_guarded(self):
        env = E2E.launch_env({"BIR_PRINT_PREVIEW_SIZE": "900x900"}, "tok", "127.0.0.1:1")
        out = E2E.apply_suite_launch_env(env, {"launch_env": {"BIR_PRINT_PREVIEW_SIZE": "1440x900"}})
        self.assertEqual(out["BIR_PRINT_PREVIEW_SIZE"], "1440x900")
        self.assertIn("BIR_PRINT_PREVIEW_SIZE", E2E.dotenv_skip_keys(out[E2E.DOTENV_SKIP]))

    def test_a_suite_print_save_path_is_inside_the_evidence_folder(self):
        with tempfile.TemporaryDirectory() as folder:
            env = E2E.launch_env({}, "tok", "127.0.0.1:1")
            out = E2E.apply_suite_launch_env(
                env,
                {"launch_env": {"BIR_PRINT_SAVE_PATH": "$out/BIR Form 2551Q.pdf"}},
                out=folder,
            )
            self.assertEqual(out["BIR_PRINT_SAVE_PATH"], str(Path(folder) / "BIR Form 2551Q.pdf"))
            self.assertIn("BIR_PRINT_SAVE_PATH", E2E.dotenv_skip_keys(out[E2E.DOTENV_SKIP]))

    def test_check_suite_validates_a_suite_launch_env(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "shot.wants", "wait_until gate-start --timeout-ms 100\n")
            for launch, wanted in (
                ({"BIR_PRINT_PREVIEW_SIZE": "1440x900"}, []),
                ({"BIR_PRINT_SAVE_PATH": "$out/BIR Form 2551Q.pdf"}, []),
                ({"BIR_SHELL_POLL": "1"}, []),
                ({"BIR_SHELL_POLL": "yes"}, ["must match"]),
                ({"BIR_PRINT_SAVE_PATH": "$out/../proof.pdf"}, ["must match"]),
                ({"BIR_PRINT_SAVE_PATH": "/tmp/proof.pdf"}, ["must match"]),
                ({"PATH": "/bin"}, ["may not name PATH"]),
                ({"BIR_PRINT_PREVIEW_SIZE": "1440"}, ["must match"]),
            ):
                with self.subTest(launch=launch):
                    suite = suite_of(folder, [{"name": "shot", "file": "shot.wants"}])
                    suite["launch_env"] = launch
                    problems = E2E.check_suite(suite)
                    for text in wanted:
                        self.assertIn(text, "\n".join(problems))
                    if not wanted:
                        self.assertEqual(problems, [])

    def test_a_launcher_can_remove_a_pinned_key_without_letting_dotenv_restore_it(self):
        env = E2E.launch_env({}, "tok", "127.0.0.1:1")
        E2E.remove_launch_key(env, "BIR_AUTH_BYPASS")
        self.assertNotIn("BIR_AUTH_BYPASS", env)
        self.assertIn("BIR_AUTH_BYPASS", E2E.dotenv_skip_keys(env[E2E.DOTENV_SKIP]))
        self.assertIn("BIR_AUTH_BYPASS", E2E.dotenv_skip_keys(env[E2E.LAUNCH_REMOVE]))
        with self.assertRaises(ValueError):
            E2E.remove_launch_key(env, "BIR_SFTP_DRY_RUN")

    def test_the_unix_agent_recipe_exports_the_dotenv_guard_after_its_env_changes(self):
        body = (ROOT / "justfile").read_text(encoding="utf-8")
        recipe = body[body.index("nsh-run-agent target db="):body.index("# Windows: the same in PowerShell")]
        self.assertIn("source scripts/dotenv-skip-guard.sh", recipe)
        self.assertIn("BIR_LAUNCH_REMOVE", recipe)
        # the removals live in the shared guard now: the recipe reads the keep list from its file and the
        # guard runs before the launch, after every env change the mode logic makes.
        self.assertIn("test-guard-keep-agent.txt", recipe)
        self.assertLess(recipe.index("test-guard-keep-agent.txt"), recipe.index("source scripts/dotenv-skip-guard.sh"))
        self.assertIn('keep="$keep BUWIZ_TRUST_KEYS"', recipe)
        self.assertIn('keep="$keep BUWIZ_RELAY_SEND"', recipe)
        self.assertLess(recipe.index('keep="$keep BUWIZ_TRUST_KEYS"'), recipe.index("source scripts/dotenv-skip-guard.sh"))
        launch = 'exec ${NSH_RUN[@]+"${NSH_RUN[@]}"} nsh run --target'
        self.assertIn(launch, recipe)
        self.assertLess(recipe.index("source scripts/dotenv-skip-guard.sh"), recipe.index(launch))
        self.assertIn('if [ -n "${BIR_AUTH_BYPASS:-}" ]; then android_dev_env=', recipe)
        self.assertIn("SIMCTL_CHILD_BIR_AUTH_BYPASS", recipe)
        self.assertIn('export SIMCTL_CHILD_BUWIZ_RELAY_SEND=1 SIMCTL_CHILD_BUWIZ_TRUST_KEYS="$BUWIZ_TRUST_KEYS"', recipe)
        self.assertIn("unset SIMCTL_CHILD_BIR_RELAY_URL", recipe)
        # the safety names themselves live in the shared guard files, never inline in the recipe
        names = (ROOT / "scripts" / "test-guard-names.txt").read_text(encoding="utf-8")
        for name in ("BIR_AUTH_BYPASS", "BIR_SFTP_LIVE", "BIR_SFTP_HOST", "BIR_RELAY_URL", "BUWIZ_SERVER_URL",
                     "BIR_DATABASE_PATH"):
            self.assertIn(name, names)

    def test_the_guard_unsets_the_test_panel_and_runtime_seams(self):
        names = (ROOT / "scripts" / "test-guard-names.txt").read_text(encoding="utf-8").split()
        for name in ("EBIR_TEST_FILE_OPEN_PATH", "EBIR_TEST_FILE_SAVE_PATH", "EBIR_TEST_OS_LOGIN",
                     "BIR_SHELL_POLL", "BIR_SEED_EXAMPLE_ALERTS", "BIR_TEST_PANIC_ON_START",
                     "BIR_HEADLESS_DETACHED", "BIR_HEADLESS_LOG", "BIR_HEADLESS_PID"):
            self.assertIn(name, names)

    def test_the_linux_agent_recipe_uses_the_wrapper_only_when_it_exists(self):
        """#913 follow-up: the pinned 24.04 wrapper is used when scripts/setup-linux-nsh.sh wrote it,
        mandatory only under NSH_LINUX_WRAPPER=1, and without it the agent runs natively as main does —
        a plain ubuntu-22.04 CI runner has no wrapper and must not exit 1."""
        body = (ROOT / "justfile").read_text(encoding="utf-8")
        recipe = body[body.index("nsh-run-agent target db="):body.index("# Windows: the same in PowerShell")]
        # opportunistic, never mandatory by default
        self.assertIn('if [ -x "$WRAPPER" ]; then', recipe)
        self.assertIn('NSH_RUN=("$WRAPPER")', recipe)
        # the hard refusal exists ONLY inside the NSH_LINUX_WRAPPER=1 branch
        refusal = 'nsh-run-agent: NSH_LINUX_WRAPPER=1 but no $WRAPPER'
        self.assertIn(refusal, recipe)
        self.assertLess(recipe.index('NSH_LINUX_WRAPPER:-}'), recipe.index(refusal))
        self.assertNotIn('nsh-run-agent: no $WRAPPER', recipe)
        # an empty NSH_RUN is the native path, and the launch line tolerates it
        self.assertIn('NSH_RUN=()', recipe)
        self.assertIn('exec ${NSH_RUN[@]+"${NSH_RUN[@]}"} nsh run --target', recipe)

    def test_the_windows_nsh_test_recipe_uses_the_emptied_environment_prologue(self):
        """The deny-list prologue is superseded for the test recipes by the emptied-environment design:
        scripts/tests/test_dotenv_guard.py pins the ordering and the exact visible environment for all of them."""
        body = (ROOT / "justfile").read_text(encoding="utf-8")
        start = body.index("[windows]\nnsh-test")
        end = body.index("\n\n#", start)
        recipe = body[start:end]
        prologue = ". ./scripts/test-env-prologue.ps1"
        self.assertIn(prologue, recipe)
        self.assertLess(recipe.index(prologue), recipe.index("cargo test"))
        self.assertNotIn("test-guard-prologue.ps1", recipe)

    def test_the_windows_agent_recipe_exports_the_dotenv_guard_after_its_env_changes(self):
        body = (ROOT / "justfile").read_text(encoding="utf-8")
        recipe = body[body.index("[windows]\nnsh-run-agent target"):body.index("# Starts the app with nsh-run-agent")]
        self.assertIn("BIR_LAUNCH_REMOVE", recipe)
        self.assertIn("test-guard-keep-agent.txt", recipe)
        self.assertLess(recipe.index("test-guard-keep-agent.txt"), recipe.index(". ./scripts/test-guard-prologue.ps1"))
        self.assertIn("$keep += @('BUWIZ_TRUST_KEYS')", recipe)
        self.assertIn("$keep += @('BUWIZ_RELAY_SEND')", recipe)
        self.assertLess(recipe.index("$keep += @('BUWIZ_TRUST_KEYS')"), recipe.index(". ./scripts/test-guard-prologue.ps1"))
        self.assertLess(recipe.index(". ./scripts/test-guard-prologue.ps1"), recipe.index("nsh run --target"))
        self.assertIn("if ($env:BIR_AUTH_BYPASS)", recipe)
        names = (ROOT / "scripts" / "test-guard-names.txt").read_text(encoding="utf-8")
        for name in ("BIR_AUTH_BYPASS", "BIR_SFTP_LIVE", "BIR_SFTP_HOST", "BIR_RELAY_URL", "BUWIZ_SERVER_URL",
                     "BIR_DATABASE_PATH"):
            self.assertIn(name, names)


class AccountsMockTests(unittest.TestCase):
    def test_parse_args_accepts_accounts_mock_and_defaults_to_the_bypass(self):
        self.assertEqual(E2E.parse_args(["macos", "smoke", "--accounts", "mock"]).accounts, "mock")
        self.assertEqual(E2E.parse_args(["macos", "smoke"]).accounts, "bypass")

    def test_mock_state_belongs_to_accounts_mock_and_is_absolute(self):
        with tempfile.TemporaryDirectory() as state:
            args = E2E.parse_args(["linux", "smoke", "--accounts", "mock", "--mock-state", state])
            self.assertEqual(args.mock_state, state)
            with self.assertRaises(E2E.SuiteError) as raised:
                E2E.parse_args(["linux", "smoke", "--mock-state", state])
            self.assertIn("--accounts mock", str(raised.exception))
        with self.assertRaises(E2E.SuiteError) as raised:
            E2E.parse_args(["linux", "smoke", "--accounts", "mock", "--mock-state", "relative/dir"])
        self.assertIn("absolute", str(raised.exception))

    def test_accounts_mock_refuses_no_launch(self):
        with self.assertRaises(E2E.SuiteError) as raised:
            E2E.parse_args(["macos", "smoke", "--accounts", "mock", "--no-launch"])
        self.assertIn("--no-launch", str(raised.exception))

    def test_accounts_mock_on_android_is_accepted(self):
        self.assertEqual(E2E.parse_args(["android", "smoke", "--accounts", "mock"]).accounts, "mock")

    def test_the_android_mock_device_folder_is_device_side_inside_test_data(self):
        db, folder = E2E.default_database("android", "20261202-010203", accounts="mock", unique="u")
        expected = PurePosixPath("/data/data/dev.goldcoders.bir/files/nsh/dev.goldcoders.bir/test-data/e2e-android-20261202-010203-u")
        self.assertEqual(folder, expected)
        self.assertEqual(db, expected / "test-data" / "bir_data.db")
        self.assertIsInstance(folder, PurePosixPath)
        self.assertNotIsInstance(folder, Path)
        self.assertTrue(E2E.is_android_device_path(folder))
        windows_spelling = PureWindowsPath("/data/data/dev.goldcoders.bir/files/nsh/dev.goldcoders.bir/test-data/x")
        self.assertTrue(E2E.is_android_device_path(windows_spelling))
        self.assertIsInstance(E2E.mock_layout_path(folder), PurePosixPath)
        self.assertNotIsInstance(E2E.mock_layout_path(folder), Path)

    def test_the_mock_launch_environment_has_no_bypass_and_points_at_the_mock(self):
        env = E2E.launch_env({"PATH": "/bin", "BIR_AUTH_BYPASS": "0", "BIR_SFTP_LIVE": "1",
                              "BUWIZ_SERVER_URL": "http://localhost:9999",
                              "BUWIZ_ACCOUNT_URL": "http://[::1]:9998"},
                             "tok", "127.0.0.1:1", accounts="mock")
        self.assertEqual(env["BIR_AUTH_BYPASS"], "0")
        self.assertEqual(env["BUWIZ_SERVER_URL"], E2E.MOCK_ACCOUNT_URL)
        self.assertEqual(env["BUWIZ_ACCOUNT_URL"], E2E.MOCK_ACCOUNT_URL)
        self.assertEqual((env["EBIR_TEST_ENV"], env["BIR_SFTP_DRY_RUN"], env["BUWIZ_NO_KEYCHAIN"]), ("1", "1", "1"))
        self.assertNotIn("BIR_SFTP_LIVE", env)
        self.assertEqual(env["E2E_ACCOUNTS"], "mock")
        self.assertEqual(env["E2E_MOCK_ACCOUNT_URL"], E2E.MOCK_ACCOUNT_URL)
        self.assertTrue(E2E.send_env_ok(env))
        bypass = E2E.launch_env({}, "tok", "127.0.0.1:1")
        self.assertEqual(bypass["BIR_AUTH_BYPASS"], "1")
        self.assertNotIn("E2E_MOCK_ACCOUNT_URL", bypass)

    def test_loopback_account_urls_are_accepted_and_replaced_by_the_mock_url(self):
        for url in ("http://127.0.0.1:1", "http://[::1]:2", "http://localhost:3", "https://localhost"):
            with self.subTest(url=url):
                env = E2E.launch_env({"BUWIZ_SERVER_URL": url, "BUWIZ_ACCOUNT_URL": url},
                                     "tok", "127.0.0.1:1", accounts="mock")
                self.assertEqual(env["BUWIZ_SERVER_URL"], E2E.MOCK_ACCOUNT_URL)
                self.assertEqual(env["BUWIZ_ACCOUNT_URL"], E2E.MOCK_ACCOUNT_URL)

    def test_accounts_mock_refuses_an_environment_auth_bypass(self):
        with self.assertRaises(E2E.SuiteError) as raised:
            E2E.launch_env({"BIR_AUTH_BYPASS": "1"}, "tok", "127.0.0.1:1", accounts="mock")
        self.assertIn("BIR_AUTH_BYPASS=1", str(raised.exception))
        self.assertIn("--accounts mock", str(raised.exception))

    def test_account_state_files_are_pinned_beside_the_runs_own_database(self):
        env = {"BUWIZ_CLOUD_ACCOUNT_FILE": "elsewhere-account", "BUWIZ_PENDING_SIGN_IN_FILE": "elsewhere-pending"}
        db = Path("scratch") / "e2e-macos-20261128-010203.db"
        paths = E2E.pin_account_state(env, db)
        self.assertEqual(paths, (Path("scratch/e2e-macos-20261128-010203.db.buwiz-cloud-account.json"),
                                 Path("scratch/e2e-macos-20261128-010203.db.buwiz-pending-sign-in.json")))
        self.assertEqual(env["BUWIZ_CLOUD_ACCOUNT_FILE"], str(paths[0]))
        self.assertEqual(env["BUWIZ_PENDING_SIGN_IN_FILE"], str(paths[1]))

    def test_the_mock_default_database_is_in_a_per_run_device_folder(self):
        home = Path("home")
        db, folder = E2E.default_database("macos", "20261128-010203", accounts="mock", home=home, unique="u")
        home = home.resolve()
        self.assertEqual(folder, home / "BuwizNsh" / "agents" / "e2e-macos-20261128-010203-u")
        self.assertEqual(db, folder / "bir_data.db")
        plain, plain_folder = E2E.default_database("macos", "20261128-010203", home=home)
        self.assertEqual(plain, home / "BuwizNsh" / "agents" / "e2e-macos-20261128-010203.db")
        self.assertIsNone(plain_folder)

    def test_device_root_flag_and_e2e_agents_dir_override_mock_bypass_and_default_out(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            home = base / "home"
            env_root = base / "env-agents"
            flag_root = base / "flag-agents"

            # Neither set -> today's ~/BuwizNsh defaults.
            self.assertEqual(
                E2E.default_out_dir("macos", "20261217-010203", env={}, home=home),
                home.resolve() / "BuwizNsh" / "evidence" / "e2e" / "macos-20261217-010203",
            )

            # E2E_AGENTS_DIR overrides mock device folder, bypass db, and default --out.
            env = {E2E.E2E_AGENTS_DIR_ENV: str(env_root)}
            mock_db, mock_dir = E2E.default_database(
                "macos", "20261217-010203", accounts="mock", home=home, unique="u", env=env
            )
            self.assertEqual(mock_dir, env_root.resolve() / "e2e-macos-20261217-010203-u")
            self.assertEqual(mock_db, mock_dir / "bir_data.db")
            bypass_db, bypass_dir = E2E.default_database(
                "macos", "20261217-010203", accounts="bypass", home=home, env=env
            )
            self.assertEqual(bypass_db, env_root.resolve() / "e2e-macos-20261217-010203.db")
            self.assertIsNone(bypass_dir)
            self.assertEqual(
                E2E.default_out_dir("macos", "20261217-010203", env=env, home=home),
                env_root.resolve() / "evidence" / "e2e" / "macos-20261217-010203",
            )

            # --device-root wins over E2E_AGENTS_DIR for all three.
            parsed = E2E.parse_args(["macos", "print-mac-guards", "--accounts", "mock", "--device-root", str(flag_root)])
            self.assertEqual(parsed.device_root, str(flag_root))
            mock_db2, mock_dir2 = E2E.default_database(
                "macos", "20261217-010203", accounts="mock", home=home, unique="u",
                device_root=parsed.device_root, env=env,
            )
            self.assertEqual(mock_dir2, flag_root.resolve() / "e2e-macos-20261217-010203-u")
            self.assertEqual(mock_db2, mock_dir2 / "bir_data.db")
            bypass_db2, bypass_dir2 = E2E.default_database(
                "macos", "20261217-010203", accounts="bypass", home=home,
                device_root=parsed.device_root, env=env,
            )
            self.assertEqual(bypass_db2, flag_root.resolve() / "e2e-macos-20261217-010203.db")
            self.assertIsNone(bypass_dir2)
            self.assertEqual(
                E2E.default_out_dir("macos", "20261217-010203", device_root=parsed.device_root, env=env, home=home),
                flag_root.resolve() / "evidence" / "e2e" / "macos-20261217-010203",
            )

    def test_accounts_mock_refuses_every_non_loopback_account_url(self):
        for name in E2E.ACCOUNT_VARS:
            for url in ("https://api.buwiz.com", "http://localhost:80@evil.example"):
                with self.subTest(name=name, url=url):
                    with self.assertRaises(E2E.SuiteError) as raised:
                        E2E.launch_env({name: url}, "tok", "127.0.0.1:1", accounts="mock")
                    self.assertIn(name, str(raised.exception))
                    self.assertIn("loopback", str(raised.exception))

    def test_a_taken_mock_port_is_refused_outright(self):
        calls = []

        def answers(addr):
            self.assertEqual(addr, E2E.MOCK_ACCOUNT_ADDR)
            return True

        def popen(*args, **kwargs):
            calls.append((args, kwargs))
            raise AssertionError("a taken port must not start another mock")

        with tempfile.TemporaryDirectory() as folder:
            log = E2E.RunLog(None, echo=False)
            with self.assertRaises(E2E.SuiteError) as raised:
                E2E.start_mock_account("just", {}, Path(folder), log, timeout_s=1,
                                       popen=popen, answers=answers, sleep=lambda seconds: None)
        self.assertEqual(calls, [])
        self.assertIn("already listens", str(raised.exception))
        self.assertIn("no health or version route", str(raised.exception))

    def test_the_mock_starts_the_android_scripts_way(self):
        class FakeProcess:
            pid = 4321
            returncode = None

            def poll(self):
                return None

        fake = FakeProcess()
        calls = []
        answers_seen = []
        sleeps = []

        def popen(command, **kwargs):
            calls.append((command, kwargs))
            return fake

        def answers(addr):
            answers_seen.append(addr)
            if len(answers_seen) > 2:
                (Path(folder) / "mock-account.log").write_text(
                    "[mock-account] listening on http://127.0.0.1:3008 (auto-approve: true)\n", encoding="utf-8")
                return True
            return False

        with tempfile.TemporaryDirectory() as folder:
            log = E2E.RunLog(None, echo=False)
            proc = E2E.start_mock_account("just", {"PATH": "/bin"}, Path(folder), log, timeout_s=5,
                                          popen=popen, answers=answers, sleep=sleeps.append)
            log_exists = (Path(folder) / "mock-account.log").exists()
        self.assertIs(proc, fake)
        self.assertEqual(calls[0][0][:3], ["just", "mock-account", "--auto-approve"])
        self.assertEqual(calls[0][0][3:], ["--bind", "127.0.0.1", "--port", "3008"])
        self.assertEqual(calls[0][1]["cwd"], E2E.ROOT)
        self.assertEqual(calls[0][1]["env"], {"PATH": "/bin"})
        if os.name == "posix":
            self.assertTrue(calls[0][1]["start_new_session"])
        self.assertEqual(len(sleeps), 1)
        self.assertTrue(log_exists)

    def test_the_mock_start_appends_state_when_given(self):
        class FakeProcess:
            pid = 4321
            returncode = None

            def poll(self):
                return None

        fake = FakeProcess()
        calls = []
        answers_seen = []

        def popen(command, **kwargs):
            calls.append((command, kwargs))
            return fake

        with tempfile.TemporaryDirectory() as folder:
            def answers(addr):
                answers_seen.append(addr)
                if len(answers_seen) > 1:
                    (Path(folder) / "mock-account.log").write_text(
                        "[mock-account] listening on http://127.0.0.1:3008 (auto-approve: true)\n",
                        encoding="utf-8")
                    return True
                return False

            log = E2E.RunLog(None, echo=False)
            E2E.start_mock_account("just", {"PATH": "/bin"}, Path(folder), log, timeout_s=5,
                                   popen=popen, answers=answers, sleep=lambda seconds: None,
                                   state_dir="/tmp/mock-state")
        self.assertEqual(calls[0][0][-2:], ["--state", "/tmp/mock-state"])

    def test_the_mock_start_appends_seeded_tins_when_given(self):
        class FakeProcess:
            pid = 4321
            returncode = None

            def poll(self):
                return None

        calls = []

        def popen(command, **kwargs):
            calls.append((command, kwargs))
            return FakeProcess()

        with tempfile.TemporaryDirectory() as folder:
            answers_seen = []

            def answers(addr):
                answers_seen.append(addr)
                if len(answers_seen) == 1:
                    return False
                (Path(folder) / "mock-account.log").write_text(
                    "[mock-account] listening on http://127.0.0.1:3008 (auto-approve: true)\n",
                    encoding="utf-8")
                return True

            log = E2E.RunLog(None, echo=False)
            E2E.start_mock_account("just", {"PATH": "/bin"}, Path(folder), log, timeout_s=5,
                                   popen=popen, answers=answers, sleep=lambda seconds: None,
                                   seed_tins=[["account-a@example.com", "000-222-333-00000", "AlphaServices"]],
                                   approve_added_tins=True, returns_online=False)
        self.assertEqual(calls[0][0][-5:], ["--approve-added-tins", "--seed-tin", "account-a@example.com",
                                            "000-222-333-00000", "AlphaServices"])

    def test_the_mock_start_hands_the_filing_record_over_in_a_file(self):
        class FakeProcess:
            pid = 4321
            returncode = None

            def poll(self):
                return None

        calls = []
        record = [["account-a@example.com", "000-222-333-00000", {"id": "f-1", "form": "2551Q"}]]
        with tempfile.TemporaryDirectory() as folder:
            def answers(addr):
                if not calls:
                    return False
                (Path(folder) / "mock-account.log").write_text(
                    "[mock-account] listening on http://127.0.0.1:3008 (auto-approve: true)\n", encoding="utf-8")
                return True

            E2E.start_mock_account("just", {"PATH": "/bin"}, Path(folder), E2E.RunLog(None, echo=False), timeout_s=5,
                                   popen=lambda command, **kwargs: calls.append(command) or FakeProcess(),
                                   answers=answers, sleep=lambda seconds: None, filings=record)
            path = Path(folder) / "mock-filings.json"
            self.assertEqual(calls[0][-2:], ["--filings", str(path)])
            self.assertEqual(json.loads(path.read_text(encoding="utf-8")), record)

    def test_a_mock_that_ends_before_listening_is_loud(self):
        class Ended:
            pid = 4321
            returncode = 2

            def poll(self):
                return 2

        with tempfile.TemporaryDirectory() as folder:
            log = E2E.RunLog(None, echo=False)
            with self.assertRaises(E2E.SuiteError) as raised:
                E2E.start_mock_account("just", {}, Path(folder), log, timeout_s=5,
                                       popen=lambda *args, **kwargs: Ended(), answers=lambda addr: False,
                                       sleep=lambda seconds: None)
        self.assertIn("exit 2", str(raised.exception))

    def test_a_dead_mock_is_not_identified_by_a_foreign_listener(self):
        class Ended:
            pid = 4321
            returncode = 1

            def poll(self):
                return 1

        answers_seen = []
        with tempfile.TemporaryDirectory() as folder:
            log = E2E.RunLog(None, echo=False)
            with self.assertRaises(E2E.SuiteError) as raised:
                E2E.start_mock_account("just", {}, Path(folder), log, timeout_s=5,
                                       popen=lambda *args, **kwargs: Ended(),
                                       answers=lambda addr: answers_seen.append(addr) or len(answers_seen) > 1,
                                       sleep=lambda seconds: None)
        self.assertIn("exit 1", str(raised.exception))

    def test_a_listener_without_the_childs_own_listening_line_is_not_ready(self):
        class Alive:
            pid = 4321
            returncode = None

            def poll(self):
                return None

        answers_seen = []
        proc = Alive()
        stops = []
        with tempfile.TemporaryDirectory() as folder:
            log = E2E.RunLog(None, echo=False)
            # The refusal stops the child. The child here is a stand-in with a made-up pid: the real stop would
            # signal whatever process group has that number on the machine running the tests, so it is replaced.
            with mock.patch.object(E2E, "stop_mock_account", side_effect=lambda p, log: stops.append(p)):
                with self.assertRaises(E2E.SuiteError) as raised:
                    E2E.start_mock_account("just", {}, Path(folder), log, timeout_s=0,
                                           popen=lambda *args, **kwargs: proc,
                                           answers=lambda addr: answers_seen.append(addr) or len(answers_seen) > 1,
                                           sleep=lambda seconds: None)
        self.assertIn("listening line", str(raised.exception))
        self.assertEqual(stops, [proc])

    def test_ctrl_c_during_mock_start_stops_the_child(self):
        class Alive:
            pid = 4321
            returncode = None

            def poll(self):
                return None

        proc = Alive()
        stops = []

        def sleep(seconds):
            raise KeyboardInterrupt

        with tempfile.TemporaryDirectory() as folder:
            log = E2E.RunLog(None, echo=False)
            with mock.patch.object(E2E, "stop_mock_account", side_effect=lambda p, log: stops.append(p)) as stop:
                with self.assertRaises(KeyboardInterrupt):
                    E2E.start_mock_account("just", {}, Path(folder), log, timeout_s=5,
                                           popen=lambda *args, **kwargs: proc, answers=lambda addr: False,
                                           sleep=sleep)
        self.assertEqual(stops, [proc])

    def test_a_mock_start_timeout_stops_the_child(self):
        class Alive:
            pid = 4321
            returncode = None

            def poll(self):
                return None

        proc = Alive()
        stops = []
        with tempfile.TemporaryDirectory() as folder:
            log = E2E.RunLog(None, echo=False)
            with mock.patch.object(E2E, "stop_mock_account", side_effect=lambda p, log: stops.append(p)):
                with self.assertRaises(E2E.SuiteError) as raised:
                    E2E.start_mock_account("just", {}, Path(folder), log, timeout_s=0,
                                           popen=lambda *args, **kwargs: proc, answers=lambda addr: False,
                                           sleep=lambda seconds: None)
        self.assertIn("did not listen", str(raised.exception))
        self.assertEqual(stops, [proc])

    def test_the_mock_is_stopped_in_its_own_process_group(self):
        proc = mock.Mock()
        proc.poll.return_value = None
        proc.pid = 4321
        log = E2E.RunLog(None, echo=False)
        if os.name == "posix":
            with mock.patch.object(E2E.os, "killpg") as killpg:
                E2E.stop_mock_account(proc, log)
            killpg.assert_any_call(4321, E2E.signal.SIGINT)
        else:
            E2E.stop_mock_account(proc, log)
            proc.send_signal.assert_called_once_with(getattr(E2E.signal, "CTRL_BREAK_EVENT", E2E.signal.SIGTERM))

    @unittest.skipUnless(os.name == "posix", "the RANLIB block is in the [unix] nsh-run-agent; Windows runs the PowerShell recipe")
    def test_nsh_run_agent_gives_the_android_build_the_ndk_ranlib(self):
        text = (E2E.ROOT / "justfile").read_text(encoding="utf-8")
        unix = text[text.index("[unix]\nnsh-run-agent"):text.index("[windows]\nnsh-run-agent")]
        start = unix.index("# NSH's CLI sets CC and AR for Android but not RANLIB")
        block = unix[start:unix.index('android_dev_env="EBIR_TEST_ENV=1"', start)]
        self.assertGreater(start, unix.index('if [ "{{target}}" = android ]; then'))
        with tempfile.TemporaryDirectory() as home:
            bin_dir = Path(home, "sdk", "ndk", "29.0.1", "toolchains", "llvm", "prebuilt", "host", "bin")
            bin_dir.mkdir(parents=True)
            (bin_dir / "llvm-ranlib").write_text("")
            names = ("RANLIB_aarch64_linux_android", "RANLIB_armv7_linux_androideabi", "RANLIB_x86_64_linux_android")
            report = "".join(f'echo "{name}=${{{name}:-unset}}"\n' for name in names)
            env = {"PATH": os.environ["PATH"], "HOME": home}
            found = subprocess.run(["bash", "-c", "set -euo pipefail\n" + block + report],
                                   env={**env, "ANDROID_HOME": str(Path(home, "sdk"))},
                                   capture_output=True, text=True, check=True).stdout.split()
            self.assertEqual(found, [f"{name}={bin_dir / 'llvm-ranlib'}" for name in names])
            kept = subprocess.run(["bash", "-c", "set -euo pipefail\n" + block + report],
                                  env={**env, "ANDROID_HOME": str(Path(home, "sdk")),
                                       "RANLIB_aarch64_linux_android": "/own/ranlib"},
                                  capture_output=True, text=True, check=True).stdout.split()
            self.assertEqual(kept[0], "RANLIB_aarch64_linux_android=/own/ranlib")
            no_ndk = subprocess.run(["bash", "-c", "set -euo pipefail\n" + block + report],
                                    env={**env, "ANDROID_HOME": str(Path(home, "none"))},
                                    capture_output=True, text=True, check=True).stdout.split()
            self.assertEqual(no_ndk, [f"{name}=unset" for name in names])
            # An SDK whose NDK has no llvm-ranlib, and an ANDROID_NDK_HOME without one: nothing set, the recipe goes on.
            Path(home, "bare", "ndk", "29.0.1").mkdir(parents=True)
            for extra in ({"ANDROID_HOME": str(Path(home, "bare"))}, {"ANDROID_NDK_HOME": str(Path(home, "bare", "ndk", "29.0.1"))}):
                bare = subprocess.run(["bash", "-c", "set -euo pipefail\n" + block + report], env={**env, **extra},
                                      capture_output=True, text=True, check=True).stdout.split()
                self.assertEqual(bare, [f"{name}=unset" for name in names])

    def test_nsh_run_agent_keeps_the_gate_on_for_accounts_mock(self):
        text = (E2E.ROOT / "justfile").read_text(encoding="utf-8")
        unix_at = text.index("[unix]\nnsh-run-agent")
        windows_at = text.index("[windows]\nnsh-run-agent")
        unix = text[unix_at:windows_at]
        windows = text[windows_at:]

        def bash_branch(script, start=0):
            marker = 'if [ "${E2E_ACCOUNTS:-bypass}" = mock ]; then'
            at = script.index(marker, start)
            else_at = script.index("else", at)
            fi_at = script.index("fi", else_at)
            return script[at:else_at], script[else_at:fi_at]

        mock_branch, bypass_branch = bash_branch(unix)
        self.assertIn("export BIR_AUTH_BYPASS=0", mock_branch)
        self.assertNotIn("export BIR_AUTH_BYPASS=", mock_branch.replace("export BIR_AUTH_BYPASS=0", ""))
        self.assertIn('BIR_DEVICE_DIR:?nsh-run-agent: mock mode needs BIR_DEVICE_DIR', mock_branch)
        self.assertIn('BIR_DATABASE_PATH:?nsh-run-agent: mock mode needs BIR_DATABASE_PATH', mock_branch)
        self.assertNotIn("unset BIR_AUTH_BYPASS", mock_branch)
        self.assertIn('export BUWIZ_SERVER_URL="$E2E_MOCK_ACCOUNT_URL"', mock_branch)
        self.assertIn('BUWIZ_ACCOUNT_URL="$E2E_MOCK_ACCOUNT_URL"', mock_branch)
        self.assertIn("export BIR_AUTH_BYPASS=1", bypass_branch)
        self.assertIn("unset BIR_DEVICE_DIR", bypass_branch)
        self.assertIn('export BUWIZ_CLOUD_ACCOUNT_FILE="$db.buwiz-cloud-account.json"', unix)
        self.assertIn('export BUWIZ_PENDING_SIGN_IN_FILE="$db.buwiz-pending-sign-in.json"', unix)
        self.assertLess(unix.index('export BIR_DATABASE_PATH="$db"'),
                        unix.index('export BUWIZ_CLOUD_ACCOUNT_FILE="$db.buwiz-cloud-account.json"'))

        android_at = unix.index('if [ "{{target}}" = android ]')
        ios_at = unix.index('if [ "{{target}}" = ios ]')
        android = unix[android_at:ios_at]
        ios = unix[ios_at:]
        self.assertIn("BUWIZ_SERVER_URL=$E2E_MOCK_ACCOUNT_URL;BUWIZ_ACCOUNT_URL=$E2E_MOCK_ACCOUNT_URL;", android)
        self.assertIn("${account_settings}", android)
        self.assertIn("${device_settings}", android)
        self.assertIn("BIR_DEVICE_DIR=${BIR_DEVICE_DIR", android)
        self.assertIn("unset BIR_DEVICE_DIR BIR_DATABASE_PATH BUWIZ_CLOUD_ACCOUNT_FILE BUWIZ_PENDING_SIGN_IN_FILE", android)
        self.assertLess(android.index("export BUWIZ_ANDROID_DEV_ENV="),
                        android.index("unset BIR_DEVICE_DIR BIR_DATABASE_PATH"))
        ios_mock_at = ios.index('if [ "${E2E_ACCOUNTS:-bypass}" = mock ]; then')
        ios_mock_end = ios.index("            else", ios_mock_at)
        ios_mock = ios[ios_mock_at:ios_mock_end]
        ios_bypass_at = ios.index('\n        else\n            case "${BIR_AUTH_BYPASS:-}"')
        ios_controlled, ios_bypass = ios[:ios_bypass_at], ios[ios_bypass_at:]
        self.assertIn("export SIMCTL_CHILD_BIR_AUTH_BYPASS=0", ios_controlled)
        self.assertIn("export SIMCTL_CHILD_BIR_DEVICE_DIR=", ios_controlled)
        self.assertNotIn("unset SIMCTL_CHILD_BIR_AUTH_BYPASS", ios_controlled)
        self.assertIn('SIMCTL_CHILD_BUWIZ_SERVER_URL="$E2E_MOCK_ACCOUNT_URL"', ios_mock)
        self.assertIn('SIMCTL_CHILD_BUWIZ_ACCOUNT_URL="$E2E_MOCK_ACCOUNT_URL"', ios_mock)
        self.assertIn('export SIMCTL_CHILD_BIR_RELAY_URL="$mock_relay_child"', ios_controlled)
        for name in ("BIR_RELAY_URL", "BUWIZ_RELAY_SEND", "BUWIZ_TRUST_KEYS"):
            self.assertIn(f"SIMCTL_CHILD_{name}", ios)
        self.assertIn("export SIMCTL_CHILD_BIR_AUTH_BYPASS=1", ios_bypass)
        self.assertIn("unset SIMCTL_CHILD_BIR_DEVICE_DIR", ios_bypass)

        ps_marker = "if ($env:E2E_ACCOUNTS -eq 'mock') {"
        ps_at = windows.index(ps_marker)
        ps_else = windows.index("} else {", ps_at)
        ps_end = windows.index("}", ps_else + len("} else {"))
        ps_mock, ps_bypass = windows[ps_at:ps_else], windows[ps_else:ps_end]
        self.assertIn("$env:BIR_AUTH_BYPASS = '0'", ps_mock)
        self.assertIn("mock mode needs BIR_DEVICE_DIR", ps_mock)
        self.assertIn("mock mode needs BIR_DATABASE_PATH", ps_mock)
        self.assertNotIn("Remove-Item Env:BIR_AUTH_BYPASS", ps_mock)
        self.assertIn("$env:BUWIZ_SERVER_URL = $env:E2E_MOCK_ACCOUNT_URL", ps_mock)
        self.assertIn("$env:BUWIZ_ACCOUNT_URL = $env:E2E_MOCK_ACCOUNT_URL", ps_mock)
        self.assertIn("$env:BIR_AUTH_BYPASS = '1'", ps_bypass)
        self.assertIn("Remove-Item Env:BIR_DEVICE_DIR", ps_bypass)
        self.assertIn("$env:BUWIZ_CLOUD_ACCOUNT_FILE = \"$($env:BIR_DATABASE_PATH).buwiz-cloud-account.json\"", windows)
        self.assertIn("$env:BUWIZ_PENDING_SIGN_IN_FILE = \"$($env:BIR_DATABASE_PATH).buwiz-pending-sign-in.json\"",
                      windows)
        self.assertIn("BUWIZ_SERVER_URL=$($env:E2E_MOCK_ACCOUNT_URL);BUWIZ_ACCOUNT_URL=$($env:E2E_MOCK_ACCOUNT_URL);",
                      windows)
        self.assertIn("$($accountSettings)", windows)
        self.assertIn("$($deviceSettings)", windows)
        self.assertIn("BIR_DATABASE_PATH=$($env:BIR_DATABASE_PATH);", windows)

    def test_phone_test_mode_carries_the_device_seam_without_a_relay(self):
        text = (E2E.ROOT / "justfile").read_text(encoding="utf-8")
        unix_at = text.index("[unix]\nnsh-run-agent")
        windows_at = text.index("[windows]\nnsh-run-agent")
        unix = text[unix_at:windows_at]
        android_at = unix.index('if [ "{{target}}" = android ]')
        ios_at = unix.index('if [ "{{target}}" = ios ]')
        android = unix[android_at:ios_at]
        ios = unix[ios_at:]

        controlled = 'if [ "${E2E_ACCOUNTS:-bypass}" = mock ] || [ "${E2E_ACCOUNTS:-bypass}" = test ]; then'
        self.assertIn(controlled, android)
        # The Android test-mode bake carries the device seam and no account host: the production pair is the
        # crate build's own, and baking it would make the Linux wrapper refuse the whole development list.
        self.assertNotIn('elif [ "${E2E_ACCOUNTS:-bypass}" = test ]; then', android)
        self.assertNotIn('BUWIZ_SERVER_URL=$BUWIZ_SERVER_URL', android)
        self.assertNotIn('BUWIZ_ACCOUNT_URL=$BUWIZ_ACCOUNT_URL', android)
        self.assertEqual(android.count('BUWIZ_SERVER_URL='), android.count('BUWIZ_SERVER_URL=$E2E_MOCK_ACCOUNT_URL'))
        self.assertEqual(android.count('BUWIZ_ACCOUNT_URL='), android.count('BUWIZ_ACCOUNT_URL=$E2E_MOCK_ACCOUNT_URL'))
        self.assertIn('BIR_DEVICE_DIR=${BIR_DEVICE_DIR:?nsh-run-agent: $E2E_ACCOUNTS mode needs BIR_DEVICE_DIR};', android)
        self.assertIn('BIR_DATABASE_PATH=${BIR_DATABASE_PATH:?nsh-run-agent: $E2E_ACCOUNTS mode needs BIR_DATABASE_PATH};', android)
        env_line = next(line for line in android.splitlines() if line.strip().startswith("export BUWIZ_ANDROID_DEV_ENV="))
        for relay_name in ("BIR_RELAY_URL", "BUWIZ_RELAY_SEND", "BUWIZ_TRUST_KEYS"):
            self.assertNotIn(relay_name, env_line)
        self.assertIn("unset BIR_DEVICE_DIR BIR_DATABASE_PATH BUWIZ_CLOUD_ACCOUNT_FILE BUWIZ_PENDING_SIGN_IN_FILE", android)

        self.assertIn(controlled, ios)
        self.assertIn("controlled account mode needs BIR_DEVICE_DIR", ios)
        self.assertIn("export SIMCTL_CHILD_BIR_AUTH_BYPASS=0", ios)
        self.assertIn('export SIMCTL_CHILD_BIR_DEVICE_DIR=', ios)
        self.assertIn('SIMCTL_CHILD_BUWIZ_SERVER_URL="$BUWIZ_SERVER_URL"', ios)
        self.assertIn('SIMCTL_CHILD_BUWIZ_ACCOUNT_URL="$BUWIZ_ACCOUNT_URL"', ios)
        self.assertIn("unset SIMCTL_CHILD_BIR_RELAY_URL", ios)
        self.assertIn("unset SIMCTL_CHILD_BUWIZ_RELAY_SEND SIMCTL_CHILD_BUWIZ_TRUST_KEYS", ios)

    def test_phone_mock_mode_account_settings_are_unchanged(self):
        text = (E2E.ROOT / "justfile").read_text(encoding="utf-8")
        unix_at = text.index("[unix]\nnsh-run-agent")
        windows_at = text.index("[windows]\nnsh-run-agent")
        unix = text[unix_at:windows_at]
        android_at = unix.index('if [ "{{target}}" = android ]')
        ios_at = unix.index('if [ "{{target}}" = ios ]')
        android = unix[android_at:ios_at]
        ios = unix[ios_at:]

        self.assertIn('account_settings="BUWIZ_SERVER_URL=$E2E_MOCK_ACCOUNT_URL;BUWIZ_ACCOUNT_URL=$E2E_MOCK_ACCOUNT_URL;"',
                      android)
        self.assertIn('SIMCTL_CHILD_BUWIZ_SERVER_URL="$E2E_MOCK_ACCOUNT_URL"', ios)
        self.assertIn('SIMCTL_CHILD_BUWIZ_ACCOUNT_URL="$E2E_MOCK_ACCOUNT_URL"', ios)
        self.assertIn('export SIMCTL_CHILD_BIR_RELAY_URL="$mock_relay_child"', ios)
        self.assertIn("unset SIMCTL_CHILD_BIR_DEVICE_DIR", ios)

    def test_android_first_run_leaves_the_sign_in_files_alone_in_bypass_mode(self):
        calls = []

        def run(command, **kwargs):
            calls.append(command)
            return subprocess.CompletedProcess(command, 0, "", "")

        with mock.patch.object(E2E, "android_adb", return_value="adb"), \
                mock.patch.object(E2E, "android_serial", return_value="emulator-5554"), \
                mock.patch.object(E2E.subprocess, "run", side_effect=run):
            E2E.fresh_android({}, mock.Mock())
        self.assertEqual(calls[0][:5], ["adb", "-s", "emulator-5554", "shell", "run-as"])
        self.assertIn(E2E.ANDROID_TEST_DB, calls[0])
        self.assertNotIn(E2E.ANDROID_TEST_ACCOUNT, calls[0])
        self.assertNotIn(E2E.ANDROID_TEST_PENDING, calls[0])

    def test_android_mock_first_run_removes_the_saved_and_pending_sign_in(self):
        calls = []

        def run(command, **kwargs):
            calls.append(command)
            return subprocess.CompletedProcess(command, 0, "", "")

        with mock.patch.object(E2E, "android_adb", return_value="adb"), \
                mock.patch.object(E2E, "android_serial", return_value="emulator-5554"), \
                mock.patch.object(E2E, "write_android_dev_env"), \
                mock.patch.object(E2E.subprocess, "run", side_effect=run):
            E2E.fresh_android({}, mock.Mock(), dev_env="PINNED\n")
        self.assertEqual(calls[0][:5], ["adb", "-s", "emulator-5554", "shell", "run-as"])
        self.assertIn(E2E.ANDROID_TEST_DB, calls[0])
        self.assertIn(E2E.ANDROID_TEST_ACCOUNT, calls[0])
        self.assertIn(E2E.ANDROID_TEST_PENDING, calls[0])

    def test_the_android_mock_dev_env_is_pinned_and_closes_the_bypass(self):
        text = E2E.android_mock_dev_env("127.0.0.1:17421", "/device/e2e-run")
        lines = text.splitlines()
        self.assertIn("BIR_AUTH_BYPASS=0", lines)
        self.assertNotIn("BIR_AUTH_BYPASS=1", lines)
        self.assertIn("BUWIZ_SERVER_URL=http://127.0.0.1:3008", lines)
        self.assertIn("BUWIZ_ACCOUNT_URL=http://127.0.0.1:3008", lines)
        self.assertIn("GPUI_AGENT_ADDR=127.0.0.1:17421", lines)
        self.assertIn("BIR_ANDROID_CAPTURES=1", lines)
        self.assertIn("BIR_DEVICE_DIR=/device/e2e-run", lines)
        protected = E2E.android_mock_dev_env("127.0.0.1:17421", "/device/e2e-run", captures=False)
        self.assertNotIn("BIR_ANDROID_CAPTURES=1", protected.splitlines())
        self.assertNotIn("BIR_SHELL_POLL=1", lines)
        polling = E2E.android_mock_dev_env("127.0.0.1:17421", "/device/e2e-run", shell_poll=True)
        self.assertIn("BIR_SHELL_POLL=1", polling.splitlines())

    def test_a_suites_shell_poll_reaches_the_phones(self):
        """An Android app and a Simulator app do not see the launcher's environment: the name is handed over by the
        runner's dev.env, the baked list and the Simulator's own variables, and the app takes it from the list."""
        runner = (ROOT / "scripts" / "e2e" / "runner.py").read_text(encoding="utf-8")
        self.assertIn('shell_poll=env.get("BIR_SHELL_POLL") == "1"', runner)
        body = (ROOT / "justfile").read_text(encoding="utf-8")
        unix = body[body.index("[unix]\nnsh-run-agent"):body.index("[windows]\nnsh-run-agent")]
        windows = body[body.index("[windows]\nnsh-run-agent"):]
        self.assertIn('android_dev_env="$android_dev_env;BIR_SHELL_POLL=1"', unix)
        self.assertIn("export SIMCTL_CHILD_BIR_SHELL_POLL=1", unix)
        self.assertLess(unix.index("source scripts/dotenv-skip-guard.sh"), unix.index("export SIMCTL_CHILD_BIR_SHELL_POLL=1"))
        self.assertIn("$androidDevEnv += ';BIR_SHELL_POLL=1'", windows)
        allowed = (ROOT / "nsh" / "src" / "dev_env.rs").read_text(encoding="utf-8").split("];", 1)[0]
        self.assertIn('"BIR_SHELL_POLL",', allowed)
        self.assertIn("|BIR_SHELL_POLL|", (ROOT / "scripts" / "setup-linux-nsh.sh").read_text(encoding="utf-8"))

    def test_android_mock_mode_overwrites_dev_env_with_the_pinned_set(self):
        calls = []

        def run(command, **kwargs):
            calls.append((command, kwargs.get("input")))
            stdout = "package:/data/app/nsh" if command[4:6] == ["pm", "path"] else ""
            return subprocess.CompletedProcess(command, 0, stdout, "")

        with mock.patch.object(E2E, "android_adb", return_value="adb"), \
                mock.patch.object(E2E, "android_serial", return_value="emulator-5554"), \
                mock.patch.object(E2E.subprocess, "run", side_effect=run):
            E2E.fresh_android({}, mock.Mock(), dev_env="BIR_AUTH_BYPASS=\nBUWIZ_SERVER_URL=http://127.0.0.1:3008\n")
        writes = [(command, text) for command, text in calls if text is not None]
        self.assertEqual(len(writes), 1)
        self.assertIn("dev.env", writes[0][0][-1])
        self.assertEqual(writes[0][1], "BIR_AUTH_BYPASS=\nBUWIZ_SERVER_URL=http://127.0.0.1:3008\n")

    def test_the_android_mock_dev_env_restores_a_previous_file(self):
        previous = "BIR_AUTH_BYPASS=1\nEBIR_TEST_ENV=1\n"
        calls = []

        def run(command, **kwargs):
            calls.append((command, kwargs.get("input")))
            if command[4:6] == ["pm", "path"]:
                return subprocess.CompletedProcess(command, 0, "package:/data/app/nsh", "")
            shell = command[-1]
            if "cat " + E2E.ANDROID_DEV_ENV in shell and "cat >" not in shell:
                return subprocess.CompletedProcess(command, 0, previous, "")
            return subprocess.CompletedProcess(command, 0, "", "")

        state = {}
        log = E2E.RunLog(None, echo=False)
        with mock.patch.object(E2E.subprocess, "run", side_effect=run):
            E2E.write_android_dev_env("adb", "emulator-5554", "PINNED\n", log, state=state)
            E2E.restore_android_dev_env(state, log)
        writes = [text for command, text in calls if text is not None]
        self.assertEqual(writes, ["PINNED\n", previous])

    def test_a_captured_mock_dev_env_is_stale_and_removed_not_restored(self):
        previous = "BIR_AUTH_BYPASS=\nBUWIZ_SERVER_URL=http://127.0.0.1:3008\n"
        calls = []

        def run(command, **kwargs):
            calls.append((command, kwargs.get("input")))
            if command[4:6] == ["pm", "path"]:
                return subprocess.CompletedProcess(command, 0, "package:/data/app/nsh", "")
            shell = command[-1]
            if "cat " + E2E.ANDROID_DEV_ENV in shell and "cat >" not in shell:
                return subprocess.CompletedProcess(command, 0, previous, "")
            return subprocess.CompletedProcess(command, 0, "", "")

        state = {}
        log = E2E.RunLog(None, echo=False)
        with mock.patch.object(E2E.subprocess, "run", side_effect=run):
            E2E.write_android_dev_env("adb", "emulator-5554", "PINNED\n", log, state=state)
            E2E.restore_android_dev_env(state, log)
        writes = [text for command, text in calls if text is not None]
        self.assertEqual(writes, ["PINNED\n"])
        self.assertTrue(any("rm -f " + E2E.ANDROID_DEV_ENV in command[-1] for command, _ in calls), calls)
        self.assertTrue(any("stale mock dev.env" in line and "not restored" in line for line in log.lines),
                        log.lines)

    def test_an_interrupted_android_dev_env_write_restores_the_previous_file_at_once(self):
        previous = "BIR_AUTH_BYPASS=1\n"
        writes = []

        def run(command, **kwargs):
            if command[4:6] == ["pm", "path"]:
                return subprocess.CompletedProcess(command, 0, "package:/data/app/nsh", "")
            shell = command[-1]
            if "cat " + E2E.ANDROID_DEV_ENV in shell and "cat >" not in shell:
                return subprocess.CompletedProcess(command, 0, previous, "")
            if kwargs.get("input") == "PINNED\n":
                writes.append(kwargs.get("input"))
                raise KeyboardInterrupt
            writes.append(kwargs.get("input"))
            return subprocess.CompletedProcess(command, 0, "", "")

        state = {}
        log = E2E.RunLog(None, echo=False)
        with mock.patch.object(E2E.subprocess, "run", side_effect=run), \
                self.assertRaises(KeyboardInterrupt):
            E2E.write_android_dev_env("adb", "emulator-5554", "PINNED\n", log, state=state)
        self.assertEqual(writes, ["PINNED\n", previous])
        self.assertFalse(state["written"])

    def test_the_android_mock_dev_env_is_removed_when_none_existed_before(self):
        calls = []

        def run(command, **kwargs):
            calls.append((command, kwargs.get("input")))
            if command[4:6] == ["pm", "path"]:
                return subprocess.CompletedProcess(command, 0, "package:/data/app/nsh", "")
            shell = command[-1]
            if "cat " + E2E.ANDROID_DEV_ENV in shell and "cat >" not in shell:
                return subprocess.CompletedProcess(command, 44, "", "not found")
            return subprocess.CompletedProcess(command, 0, "", "")

        state = {}
        log = E2E.RunLog(None, echo=False)
        with mock.patch.object(E2E.subprocess, "run", side_effect=run):
            E2E.write_android_dev_env("adb", "emulator-5554", "PINNED\n", log, state=state)
            E2E.restore_android_dev_env(state, log)
        self.assertTrue(any("rm -f " + E2E.ANDROID_DEV_ENV in command[-1] for command, _ in calls), calls)

    def test_a_bypass_android_run_refuses_a_dev_env_with_mock_settings(self):
        def run(command, **kwargs):
            if command[4:6] == ["pm", "path"]:
                return subprocess.CompletedProcess(command, 0, "package:/data/app/nsh", "")
            return subprocess.CompletedProcess(
                command, 0, "BIR_AUTH_BYPASS=\nBUWIZ_SERVER_URL=http://127.0.0.1:3008\n", "")

        log = E2E.RunLog(None, echo=False)
        with mock.patch.object(E2E, "android_adb", return_value="adb"), \
                mock.patch.object(E2E.subprocess, "run", side_effect=run), \
                self.assertRaises(E2E.SuiteError) as raised:
            E2E.assert_android_dev_env_not_mock({"ANDROID_SERIAL": "emulator-5554"}, log)
        message = str(raised.exception)
        self.assertIn("dev.env", message)
        self.assertIn("mock", message)
        self.assertIn("remove it: adb -s emulator-5554 shell run-as dev.goldcoders.bir rm -f "
                      "files/nsh/dev.goldcoders.bir/dev.env", message)
        self.assertNotIn("or run --accounts mock", message)
        self.assertNotIn("3008", message, "the refusal names the settings, not the file's contents")

    def test_a_bypass_android_dev_env_check_without_an_emulator_is_a_suite_error(self):
        with mock.patch.object(E2E, "android_adb", return_value="adb"), \
                mock.patch.object(E2E, "android_serial", return_value=None), \
                self.assertRaises(E2E.SuiteError) as raised:
            E2E.assert_android_dev_env_not_mock({}, E2E.RunLog(None, echo=False))
        self.assertIn("no Android emulator is online", str(raised.exception))

    def test_mock_dev_env_settings_are_found_by_key_without_repeating_values(self):
        mock = "BIR_AUTH_BYPASS=1\nBUWIZ_SERVER_URL=http://localhost:3008/\n"
        self.assertEqual(E2E.android_dev_env_mock_settings(mock), ["BUWIZ_SERVER_URL"])
        plain = "BIR_AUTH_BYPASS=1\nBUWIZ_SERVER_URL=http://localhost:3009\n"
        self.assertEqual(E2E.android_dev_env_mock_settings(plain), [])

    def test_a_dev_env_read_error_does_not_repeat_file_contents(self):
        def run(command, **kwargs):
            if command[4:6] == ["pm", "path"]:
                return subprocess.CompletedProcess(command, 0, "package:/data/app/nsh", "")
            return subprocess.CompletedProcess(command, 1, "BUWIZ_TRUST_KEYS=partial-secret\n", "")

        with mock.patch.object(E2E.subprocess, "run", side_effect=run), \
                self.assertRaises(E2E.SuiteError) as raised:
            E2E.read_android_dev_env("adb", "emulator-5554")
        self.assertNotIn("partial-secret", str(raised.exception))

    def test_a_bypass_android_run_accepts_a_plain_dev_env(self):
        def run(command, **kwargs):
            if command[4:6] == ["pm", "path"]:
                return subprocess.CompletedProcess(command, 0, "package:/data/app/nsh", "")
            return subprocess.CompletedProcess(command, 0, "BIR_AUTH_BYPASS=1\nEBIR_TEST_ENV=1\n", "")

        log = E2E.RunLog(None, echo=False)
        with mock.patch.object(E2E, "android_adb", return_value="adb"), \
                mock.patch.object(E2E.subprocess, "run", side_effect=run):
            E2E.assert_android_dev_env_not_mock({"ANDROID_SERIAL": "emulator-5554"}, log)

    def test_the_bypass_android_dev_env_check_runs_before_launch(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            write(folder, "x.wants", "click x\n")
            suite = write(folder, "s.json", json.dumps({"v": 1, "recipes": [{"name": "x", "file": "x.wants"}]}))
            args = E2E.parse_args(["android", str(suite), "--db", str(folder / "scratch.db"),
                                   "--out", str(folder / "out")])

            class AliveProcess:
                def poll(self):
                    return None

            with mock.patch.object(E2E, "check_suite", return_value=[]), \
                    mock.patch.object(E2E, "port_answers", return_value=False), \
                    mock.patch.object(E2E, "assert_android_dev_env_not_mock",
                                      side_effect=E2E.SuiteError("stale mock dev.env")) as guard, \
                    mock.patch.object(E2E, "fresh_android") as fresh, \
                    mock.patch.object(E2E, "launch", return_value=AliveProcess()) as launched, \
                    mock.patch.object(E2E, "wait_for", return_value=True), \
                    mock.patch.object(E2E, "app_info", side_effect=lambda *rest: {"device_dir": launched[0][1]["BIR_DEVICE_DIR"], "rooms_mode": True, "database_path": str(Path(launched[0][1]["BIR_DEVICE_DIR"]) / "rooms" / "room" / "bir_data.db")}), \
                    mock.patch.object(E2E, "run_entry", return_value={"name": "x", "status": "pass", "ms": 0}), \
                    mock.patch.object(E2E, "stop"), mock.patch.object(E2E, "close_device"):
                with self.assertRaises(E2E.SuiteError):
                    E2E.run(args)
            guard.assert_called_once()
            fresh.assert_not_called()
            launched.assert_not_called()

    def test_gate_preflight_requires_the_real_gate_node_and_names_bypass_sources(self):
        class PastGate:
            def snapshot(self):
                return {"tree": {"nodes": [{"id": "home", "role": "group"}]}}

        with self.assertRaises(E2E.SuiteError) as raised:
            E2E.assert_sign_in_gate(PastGate())
        message = str(raised.exception)
        self.assertIn("the app started past the sign-in gate", message)
        self.assertIn("a bypass reached it", message)
        for source in (".env", "wrapper", "dev.env", "SIMCTL_CHILD"):
            self.assertIn(source, message)

    def test_gate_preflight_accepts_gate_root(self):
        class AtGate:
            def snapshot(self):
                return {"tree": {"nodes": [{"id": "gate-root", "role": "group"}]}}

        E2E.assert_sign_in_gate(AtGate())

    def test_gate_preflight_waits_for_a_late_gate(self):
        class Clock:
            def __init__(self):
                self.now = 0.0

            def sleep(self, seconds):
                self.now += seconds

        class Driver:
            def __init__(self):
                self.trees = [
                    {"tree": {"nodes": []}},
                    {"tree": {"nodes": []}},
                    {"tree": {"nodes": [{"id": "gate-root", "role": "group"}]}},
                ]

            def snapshot(self):
                return self.trees.pop(0)

        clock = Clock()
        driver = Driver()
        E2E.assert_sign_in_gate(driver, timeout_s=5, poll_s=0.5, sleep=clock.sleep, now=lambda: clock.now)
        self.assertEqual(driver.trees, [])
        self.assertEqual(clock.now, 1.0)

    def test_gate_preflight_refuses_home_at_once(self):
        class Driver:
            def __init__(self):
                self.snapshots = 0

            def snapshot(self):
                self.snapshots += 1
                return {"tree": {"nodes": [{"id": "home", "role": "group"}]}}

        driver = Driver()
        with self.assertRaises(E2E.SuiteError) as raised:
            E2E.assert_sign_in_gate(driver, timeout_s=5, poll_s=0.5, sleep=lambda seconds: None,
                                    now=lambda: 0.0)
        self.assertEqual(driver.snapshots, 1)
        self.assertIn("home", str(raised.exception))
        self.assertIn("gate-root", str(raised.exception))

    def test_gate_preflight_refuses_when_nothing_shows_before_the_timeout(self):
        class Clock:
            def __init__(self):
                self.now = 0.0

            def sleep(self, seconds):
                self.now += seconds

        class Driver:
            def snapshot(self):
                return {"tree": {"nodes": []}}

        clock = Clock()
        with self.assertRaises(E2E.SuiteError) as raised:
            E2E.assert_sign_in_gate(Driver(), timeout_s=1, poll_s=0.5, sleep=clock.sleep,
                                    now=lambda: clock.now)
        self.assertGreaterEqual(clock.now, 1.0)
        self.assertIn("gate-root", str(raised.exception))

    @mock.patch.dict(os.environ, clean_env(), clear=True)
    def test_a_mock_run_refuses_a_past_gate_app_before_the_first_recipe(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            write(folder, "x.wants", "click x\n")
            suite = write(folder, "s.json", json.dumps({"v": 1, "recipes": [{"name": "x", "file": "x.wants"}]}))
            db = folder / "scratch.db"
            out = folder / "out"
            args = E2E.parse_args(["macos", str(suite), "--accounts", "mock", "--out", str(out)])
            entries = []

            class AliveProcess:
                def poll(self):
                    return None

            class FakeAgent:
                def __init__(self, *args, **kwargs):
                    pass

                def hello(self):
                    return {"ready": True, "platform": "desktop", "features": []}

                def snapshot(self):
                    return {"tree": {"nodes": [{"id": "home", "role": "group"}]}}

            real_database = E2E.default_database

            def database(target, stamp, accounts="bypass"):
                return real_database(target, stamp, accounts=accounts, home=folder / "home", unique="test")

            with mock.patch.object(E2E, "check_suite", return_value=[]), \
                    mock.patch.object(E2E, "port_answers", return_value=False), \
                    mock.patch.object(E2E, "default_database", side_effect=database), \
                    mock.patch.object(E2E, "start_mock_account", return_value=AliveProcess()), \
                    mock.patch.object(E2E, "sign_in_mock_account", return_value={"name": "sign-in-mock", "status": "pass", "ms": 0}), \
                    mock.patch.object(E2E, "launch", return_value=AliveProcess()), \
                    mock.patch.object(E2E, "wait_for_device_marker", return_value={}), \
                    mock.patch.object(E2E, "Agent", FakeAgent), \
                    mock.patch.object(E2E, "installed_cli_version", return_value="test"), \
                    mock.patch.object(E2E, "git_head", return_value="test"), \
                    mock.patch.object(E2E, "app_database", return_value="test"), \
                    mock.patch.object(E2E, "run_entry", side_effect=lambda *a: entries.append(a) or {"status": "pass"}), \
                    mock.patch.object(E2E, "stop"), mock.patch.object(E2E, "stop_mock_account"):
                with self.assertRaises(E2E.SuiteError) as raised:
                    E2E.run(args)
            self.assertIn("the app started past the sign-in gate", str(raised.exception))
            self.assertEqual(entries, [])

    def test_an_android_mock_device_folder_is_created_before_dev_env(self):
        calls = []

        def run(command, **kwargs):
            calls.append(command)
            rc = 1 if command[-2:] == ["-e", "/device/e2e-run"] else 0
            stdout = "package:/data/app/nsh" if command[4:6] == ["pm", "path"] else ""
            return subprocess.CompletedProcess(command, rc, stdout, "")

        with mock.patch.object(E2E, "android_adb", return_value="adb"), \
                mock.patch.object(E2E, "android_serial", return_value="emulator-5554"), \
                mock.patch.object(E2E.subprocess, "run", side_effect=run):
            E2E.fresh_android({}, mock.Mock(), dev_env="BIR_DEVICE_DIR=/device/e2e-run\n")
        flat = [" ".join(command) for command in calls]
        self.assertTrue(any("test -e /device/e2e-run" in command for command in flat), flat)
        self.assertTrue(any("mkdir -p /device/e2e-run" in command for command in flat), flat)
        self.assertLess(next(i for i, command in enumerate(flat) if "mkdir -p /device/e2e-run" in command),
                        next(i for i, command in enumerate(flat) if "dev.env" in command), flat)

    def test_an_android_mock_device_folder_is_refused_when_not_fresh(self):
        def run(command, **kwargs):
            return subprocess.CompletedProcess(command, 0, "", "")

        with mock.patch.object(E2E.subprocess, "run", side_effect=run), \
                self.assertRaises(E2E.SuiteError) as raised:
            E2E.android_prepare_device_dir("adb", "emulator-5554", "/device/e2e-run")
        self.assertIn("already exists", str(raised.exception))

    def test_mock_parse_refusals_are_one_e2e_line_and_exit_2(self):
        cases = (
            ["macos", "smoke", "--accounts", "mock", "--db", "x"],
            ["android", "smoke", "--accounts", "mock", "--db", "x"],
        )
        for argv in cases:
            with self.subTest(argv=argv):
                err = io.StringIO()
                with mock.patch.object(sys, "stderr", err):
                    self.assertEqual(E2E.main(argv), 2)
                lines = err.getvalue().strip().splitlines()
                self.assertEqual(len(lines), 1, err.getvalue())
                self.assertTrue(lines[0].startswith("e2e: "), err.getvalue())
                self.assertNotIn("Traceback", err.getvalue())

    def run_fake_mock_suite(self, folder, recipes, events, database="test", info_override=None):
        folder = Path(folder)
        for name in {entry["file"] for entry in recipes}:
            write(folder, name, "click x\n")
        suite = write(folder, "s.json", json.dumps({"v": 1, "recipes": recipes}))
        args = E2E.parse_args(["macos", str(suite), "--accounts", "mock", "--out", str(folder / "out")])

        class AliveProcess:
            def poll(self):
                return None

        class FakeAgent:
            def __init__(self, *args, **kwargs):
                self.env = args[2] if len(args) > 2 and isinstance(args[2], dict) else {}

            def hello(self):
                return {"ready": True, "platform": "desktop", "features": []}

            def snapshot(self):
                return {"tree": {"nodes": [{"id": "gate-root", "role": "group"}]}}

            def run(self, *args, **kwargs):
                events.append("sign-in:" + (args[1] if len(args) > 1 else args[0]))
                return 0, "", ""

            def json(self, *args, **kwargs):
                events.append("app.info")
                device = self.env.get("BIR_DEVICE_DIR", "")
                info = {"device_dir": device, "rooms_mode": True}
                if database:
                    info["database_path"] = str(Path(device) / "rooms" / "room" / "bir_data.db")
                if info_override is not None:
                    info = info_override
                return 0, {"ok": True, "result": info}, ""

        def run_entry(index, entry, *rest):
            events.append("recipe:" + entry["name"])
            return {"name": entry["name"], "status": "pass", "ms": 0}

        def default_database_for_test(target, stamp, accounts="bypass"):
            if accounts == "mock":
                device = (folder / "home" / "BuwizNsh" / "agents" / f"e2e-{target}-{stamp}-test").resolve()
                return device / "bir_data.db", device
            return (folder / "home" / "BuwizNsh" / "agents" / f"e2e-{target}-{stamp}.db").resolve(), None

        def fast_layout(data, context, log, need_database=False):
            return REAL_MOCK_LAYOUT_IS_PROVEN(data, context, log, need_database=need_database, timeout_s=0,
                               sleep=lambda seconds: None, now=lambda: 0.0)

        def launch(target, db, env, out, log, just):
            device = Path(env["BIR_DEVICE_DIR"])
            marker = {"device_dir": str(device.resolve()), "rooms": True, "pid": os.getpid(), "seam": 1}
            (device / E2E.DEVICE_MARKER_NAME).write_text(json.dumps(marker), encoding="utf-8")
            room = device / "rooms" / "room"
            room.mkdir(parents=True, exist_ok=True)
            (room / "bir_data.db").write_text("db", encoding="utf-8")
            return AliveProcess()

        patches = [mock.patch.object(E2E, "check_suite", return_value=[]),
                   mock.patch.object(E2E, "port_answers", return_value=False),
                   mock.patch.object(E2E, "default_database", side_effect=default_database_for_test),
                   mock.patch.object(E2E, "start_mock_account", return_value=AliveProcess()),
                   mock.patch.object(E2E, "sign_in_mock_account", return_value={"name": "sign-in-mock", "status": "pass", "ms": 0}),
                   mock.patch.object(E2E, "launch", side_effect=launch),
                   mock.patch.object(E2E, "Agent", FakeAgent),
                   mock.patch.object(E2E, "installed_cli_version", return_value="test"),
                   mock.patch.object(E2E, "git_head", return_value="test"),
                   mock.patch.object(E2E, "mock_layout_is_proven", side_effect=fast_layout),
                   mock.patch.object(E2E, "run_entry", side_effect=run_entry),
                   mock.patch.object(E2E, "stop"), mock.patch.object(E2E, "stop_mock_account")]
        for patch in patches:
            patch.start()
            self.addCleanup(patch.stop)
        return args

    @mock.patch.dict(os.environ, clean_env(), clear=True)
    def test_a_mock_run_uses_and_removes_a_per_run_database_folder(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            write(folder, "x.wants", "click x\n")
            suite = write(folder, "s.json", json.dumps({"v": 1, "recipes": [{"name": "x", "file": "x.wants"}]}))
            args = E2E.parse_args(["macos", str(suite), "--accounts", "mock", "--out", str(folder / "out")])
            launched = []

            class AliveProcess:
                def poll(self):
                    return None

            class FakeAgent:
                def __init__(self, *args, **kwargs):
                    pass

                def hello(self):
                    return {"ready": True, "platform": "desktop", "features": []}

                def snapshot(self):
                    return {"tree": {"nodes": [{"id": "gate-root", "role": "group"}]}}

            real_database = E2E.default_database

            def database(target, stamp, accounts="bypass"):
                return real_database(target, stamp, accounts=accounts, home=folder / "home", unique="test")

            def launch(target, db, env, out, log, just):
                launched.append((db, dict(env)))
                device = Path(env["BIR_DEVICE_DIR"])
                marker = {"device_dir": str(device.resolve()), "rooms": True, "pid": os.getpid(), "seam": 1}
                (device / E2E.DEVICE_MARKER_NAME).write_text(json.dumps(marker), encoding="utf-8")
                room = device / "rooms" / "room"
                room.mkdir(parents=True, exist_ok=True)
                (room / "bir_data.db").write_text("db", encoding="utf-8")
                return AliveProcess()

            os.environ["BIR_DATABASE_PATH"] = str(folder / "repository-dotenv-leak.db")
            with mock.patch.object(E2E, "check_suite", return_value=[]), \
                    mock.patch.object(E2E, "port_answers", return_value=False), \
                    mock.patch.object(E2E, "default_database", side_effect=database), \
                    mock.patch.object(E2E, "start_mock_account", return_value=AliveProcess()), \
                    mock.patch.object(E2E, "sign_in_mock_account", return_value={"name": "sign-in-mock", "status": "pass", "ms": 0}), \
                    mock.patch.object(E2E, "launch", side_effect=launch), \
                    mock.patch.object(E2E, "Agent", FakeAgent), \
                    mock.patch.object(E2E, "installed_cli_version", return_value="test"), \
                    mock.patch.object(E2E, "git_head", return_value="test"), \
                    mock.patch.object(E2E, "app_info", side_effect=lambda *rest: {
                        "device_dir": launched[0][1]["BIR_DEVICE_DIR"], "rooms_mode": True,
                        "database_path": str(Path(launched[0][1]["BIR_DEVICE_DIR"]) / "rooms" / "room" / "bir_data.db")}), \
                    mock.patch.object(E2E, "run_entry", return_value={"name": "x", "status": "pass", "ms": 0}), \
                    mock.patch.object(E2E, "stop"), mock.patch.object(E2E, "stop_mock_account"):
                self.assertEqual(E2E.run(args), 0)
            self.assertEqual(len(launched), 1)
            db, env = launched[0]
            device = Path(env["BIR_DEVICE_DIR"])
            self.assertTrue(device.name.startswith("e2e-macos-"), device)
            self.assertTrue(device.name.endswith("-test"), device)
            self.assertEqual(db, Path(env["BIR_DATABASE_PATH"]),
                         "the positional database must be the runner's own, never a .env value")
            self.assertEqual(db, device / "bir_data.db")
            self.assertFalse(device.exists(), "the per-run device folder goes with the run")

    @mock.patch.dict(os.environ, clean_env(), clear=True)
    def test_the_marker_wait_starts_after_the_windows_hello(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            write(folder, "x.wants", "click x\n")
            suite = write(folder, "s.json", json.dumps({"v": 1, "recipes": [{"name": "x", "file": "x.wants"}]}))
            args = E2E.parse_args(["macos", str(suite), "--accounts", "mock", "--out", str(folder / "out")])
            events = []

            class AliveProcess:
                def poll(self):
                    return None

            class FakeAgent:
                def __init__(self, *args, **kwargs):
                    pass

                def hello(self):
                    return {"ready": True, "platform": "desktop", "features": []}

                def snapshot(self):
                    return {"tree": {"nodes": [{"id": "gate-root", "role": "group"}]}}

            real_database = E2E.default_database

            def database(target, stamp, accounts="bypass"):
                return real_database(target, stamp, accounts=accounts, home=folder / "home", unique="test")

            def wait_for(agent, proc, timeout, log, what):
                events.append(what)
                if what == "window plane":
                    return agent.hello()
                return None

            def marker(*args, **kwargs):
                events.append("device-marker")
                if "window plane" not in events:
                    raise AssertionError("the device-marker wait started before the window plane hello")
                self.assertEqual(kwargs.get("timeout_s"), 10)
                return {}

            with mock.patch.object(E2E, "check_suite", return_value=[]), \
                    mock.patch.object(E2E, "port_answers", return_value=False), \
                    mock.patch.object(E2E, "default_database", side_effect=database), \
                    mock.patch.object(E2E, "start_mock_account", return_value=AliveProcess()), \
                    mock.patch.object(E2E, "sign_in_mock_account", return_value={"name": "sign-in-mock", "status": "pass", "ms": 0}), \
                    mock.patch.object(E2E, "launch", return_value=AliveProcess()), \
                    mock.patch.object(E2E, "wait_for", side_effect=wait_for), \
                    mock.patch.object(E2E, "wait_for_device_marker", side_effect=marker), \
                    mock.patch.object(E2E, "Agent", FakeAgent), \
                    mock.patch.object(E2E, "installed_cli_version", return_value="test"), \
                    mock.patch.object(E2E, "git_head", return_value="test"), \
                    mock.patch.object(E2E, "mock_layout_is_proven", return_value=True), \
                    mock.patch.object(E2E, "run_entry", return_value={"name": "x", "status": "pass", "ms": 0}), \
                    mock.patch.object(E2E, "stop"), mock.patch.object(E2E, "stop_mock_account"):
                self.assertEqual(E2E.run(args), 0)
            self.assertLess(events.index("window plane"), events.index("device-marker"))

    @mock.patch.dict(os.environ, clean_env(), clear=True)
    def test_a_refused_preexisting_mock_folder_is_not_removed(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            write(folder, "x.wants", "click x\n")
            suite = write(folder, "s.json", json.dumps({"v": 1, "recipes": [{"name": "x", "file": "x.wants"}]}))
            args = E2E.parse_args(["macos", str(suite), "--accounts", "mock", "--out", str(folder / "out")])
            device = folder / "home" / "BuwizNsh" / "agents" / "e2e-macos-test"
            device.mkdir(parents=True)
            sentinel = device / "keep"
            sentinel.write_text("not this run's folder", encoding="utf-8")

            def database(target, stamp, accounts="bypass"):
                return device / "bir_data.db", device

            with mock.patch.object(E2E, "check_suite", return_value=[]), \
                    mock.patch.object(E2E, "port_answers", return_value=False), \
                    mock.patch.object(E2E, "default_database", side_effect=database), \
                    mock.patch.object(E2E, "start_mock_account") as start_mock:
                with self.assertRaises(E2E.SuiteError) as raised:
                    E2E.run(args)
            self.assertIn("already exists", str(raised.exception))
            start_mock.assert_not_called()
            self.assertEqual(sentinel.read_text(encoding="utf-8"), "not this run's folder")
            self.assertTrue(device.exists())

    @mock.patch.dict(os.environ, clean_env(), clear=True)
    def test_the_rooms_database_proof_waits_for_sign_in_and_precedes_the_first_write_recipe(self):
        with tempfile.TemporaryDirectory() as folder:
            events = []
            recipes = [
                {"name": "sign-in-start", "file": "a.wants", "sign_in": True},
                {"name": "sign-in-finish", "file": "b.wants", "sign_in": True},
                {"name": "write", "file": "c.wants"},
            ]
            args = self.run_fake_mock_suite(folder, recipes, events)
            self.assertEqual(E2E.run(args), 0)
        self.assertEqual(events, ["recipe:sign-in-start", "recipe:sign-in-finish", "app.info", "recipe:write"])

    @mock.patch.dict(os.environ, clean_env(), clear=True)
    def test_a_mock_write_recipe_does_not_run_without_the_rooms_database_proof(self):
        with tempfile.TemporaryDirectory() as folder:
            events = []
            args = self.run_fake_mock_suite(folder, [{"name": "write", "file": "a.wants"}], events,
                                            database=None)
            with self.assertRaises(E2E.SuiteError) as raised:
                E2E.run(args)
        self.assertIn("database_path", str(raised.exception))
        self.assertEqual(events, ["app.info"])

    @mock.patch.dict(os.environ, clean_env(), clear=True)
    def test_the_post_sign_in_proof_refuses_a_bad_rooms_layout_or_outside_the_run_folder(self):
        for shape, expected in (("missing", "device_dir"), ("partial", "rooms_mode"), ("outside", "outside")):
            with self.subTest(expected=expected), tempfile.TemporaryDirectory() as folder:
                root = Path(folder) / "device"
                root.mkdir()
                info = {"device_dir": str(root)}
                if shape == "missing":
                    info = {}
                elif shape == "outside":
                    info["rooms_mode"] = True
                    info["database_path"] = str(root / "bir_data.db")
                events = []
                args = self.run_fake_mock_suite(folder, [{"name": "write", "file": "a.wants"}], events,
                                                info_override=info)
                with self.assertRaises(E2E.SuiteError) as raised:
                    E2E.run(args)
                self.assertIn(expected, str(raised.exception))
                self.assertEqual(events, ["app.info"])

    @mock.patch.dict(os.environ, clean_env(), clear=True)
    def test_a_recipe_failure_still_stops_the_mock(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            write(folder, "x.wants", "click x\n")
            suite = write(folder, "s.json", json.dumps({"v": 1, "recipes": [{"name": "x", "file": "x.wants"}]}))
            args = E2E.parse_args(["macos", str(suite), "--accounts", "mock", "--out", str(folder / "out")])

            class AliveProcess:
                def poll(self):
                    return None

            class FakeAgent:
                def __init__(self, *args, **kwargs):
                    pass

                def hello(self):
                    return {"ready": True, "platform": "desktop", "features": []}

                def snapshot(self):
                    return {"tree": {"nodes": [{"id": "gate-root", "role": "group"}]}}

            real_database = E2E.default_database

            def database(target, stamp, accounts="bypass"):
                return real_database(target, stamp, accounts=accounts, home=folder / "home", unique="test")

            with mock.patch.object(E2E, "check_suite", return_value=[]), \
                    mock.patch.object(E2E, "port_answers", return_value=False), \
                    mock.patch.object(E2E, "default_database", side_effect=database), \
                    mock.patch.object(E2E, "start_mock_account", return_value=AliveProcess()), \
                    mock.patch.object(E2E, "sign_in_mock_account", return_value={"name": "sign-in-mock", "status": "pass", "ms": 0}), \
                    mock.patch.object(E2E, "launch", return_value=AliveProcess()), \
                    mock.patch.object(E2E, "wait_for_device_marker", return_value={}), \
                    mock.patch.object(E2E, "Agent", FakeAgent), \
                    mock.patch.object(E2E, "installed_cli_version", return_value="test"), \
                    mock.patch.object(E2E, "git_head", return_value="test"), \
                    mock.patch.object(E2E, "mock_layout_is_proven", return_value=True), \
                    mock.patch.object(E2E, "run_entry", return_value={"name": "x", "status": "fail", "ms": 0,
                                                                       "steps": []}), \
                    mock.patch.object(E2E, "stop"), \
                    mock.patch.object(E2E, "stop_mock_account") as stop_mock:
                self.assertEqual(E2E.run(args), 1)
            stop_mock.assert_called_once()

    def test_mock_relay_launch_env_is_runner_pinned_loopback_only(self):
        env = E2E.launch_env({"BUWIZ_RELAY_SEND": "1", "BUWIZ_TRUST_KEYS": "inherited"},
                             "tok", "127.0.0.1:1", accounts="mock", mock_relay=True)
        self.assertEqual(env["BUWIZ_RELAY_SEND"], "1")
        self.assertEqual(env["BUWIZ_TRUST_KEYS"], E2E.MOCK_TRUST_KEY)
        self.assertEqual(env["BUWIZ_SERVER_URL"], E2E.MOCK_ACCOUNT_URL)
        skipped = E2E.dotenv_skip_keys(env[E2E.DOTENV_SKIP])
        self.assertIn("BUWIZ_RELAY_SEND", skipped)
        self.assertIn("BUWIZ_TRUST_KEYS", skipped)

    def test_ordinary_mock_launch_env_pins_the_test_trust_key_without_enabling_sends(self):
        env = E2E.launch_env({"BUWIZ_TRUST_KEYS": "inherited"}, "tok", "127.0.0.1:1", accounts="mock")
        self.assertEqual(env["BUWIZ_TRUST_KEYS"], E2E.MOCK_TRUST_KEY)
        self.assertNotIn("BUWIZ_RELAY_SEND", env)
        self.assertIn("BUWIZ_TRUST_KEYS", E2E.dotenv_skip_keys(env[E2E.DOTENV_SKIP]))

    def test_the_mock_relay_suite_needs_mock_mode(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "sign-in.wants", "type gate-email $account_review\nwait_until --timeout-ms 100 gate-code-boxes\n")
            suite = suite_of(folder, [{"name": "sign-in", "file": "sign-in.wants", "sign_in": True}])
            suite["mock_relay"] = True
            problems = "\n".join(E2E.check_suite(suite, extra_params=E2E.mock_account_params(), accounts="bypass"))
            self.assertIn('suite "mock_relay" needs --accounts mock', problems)
            self.assertEqual(E2E.check_suite(suite, extra_params=E2E.mock_account_params(), accounts="mock"), [])
            suite["plant"] = "solo-fixture"
            self.assertEqual(E2E.check_suite(suite, extra_params=E2E.mock_account_params(), accounts="mock"), [])

    def test_mock_counts_are_validated_and_counted_from_the_mock_log(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "sign-in.wants", "type gate-email $account_review\nwait_until --timeout-ms 100 gate-code-boxes\n")
            suite = suite_of(folder, [{"name": "sign-in", "file": "sign-in.wants", "sign_in": True}])
            suite["mock_counts"] = {"ticket_posts": 1, "submission_posts": 0}
            problems = "\n".join(E2E.check_suite(suite, extra_params=E2E.mock_account_params(), accounts="mock"))
            self.assertIn('suite "mock_counts" needs "mock_relay": true', problems)
            suite["mock_relay"] = True
            self.assertEqual(E2E.check_suite(suite, extra_params=E2E.mock_account_params(), accounts="mock"), [])
            log = Path(folder) / "mock-account.log"
            log.write_text("[mock-account] POST /api/tickets\n[mock-account] POST /api/tickets\n", encoding="utf-8")
            self.assertEqual(E2E.mock_count_problems(log, suite["mock_counts"]),
                             ["POST /api/tickets: 2 POST(s), expected 1"])
            log.write_text("[mock-account] POST /api/tickets\n", encoding="utf-8")
            self.assertEqual(E2E.mock_count_problems(log, suite["mock_counts"]), [])

    def test_the_mock_starts_the_review_account_as_practice_when_asked(self):
        class FakeProcess:
            pid = 4321
            returncode = None
            def poll(self):
                return None
        fake = FakeProcess()
        calls = []
        def popen(command, **kwargs):
            calls.append(command)
            return fake
        calls_to_answers = []
        def answers(addr):
            calls_to_answers.append(addr)
            if len(calls_to_answers) > 2:
                Path(folder, "mock-account.log").write_text(
                    "[mock-account] listening on http://127.0.0.1:3008 (auto-approve: true)\n", encoding="utf-8")
                return True
            return False
        with tempfile.TemporaryDirectory() as folder:
            log = E2E.RunLog(None, echo=False)
            proc = E2E.start_mock_account("just", {}, Path(folder), log, timeout_s=1, popen=popen,
                                          answers=answers, sleep=lambda seconds: None,
                                          practice=E2E.MOCK_REVIEW_ACCOUNT)
        self.assertIs(proc, fake)
        self.assertEqual(calls[0][-2:], ["--practice", E2E.MOCK_REVIEW_ACCOUNT])

    def test_the_fixture_addresses_and_code_sequence_are_invented(self):
        params = E2E.mock_account_params()
        self.assertEqual(params["account_a"], "account-a@example.com")
        self.assertEqual(params["account_b"], "account-b@example.com")
        self.assertEqual(params["code_1"], "246810")
        self.assertEqual(params["code_2"], "246811")
        self.assertEqual(params["code_8"], "246817")
        self.assertTrue(all(value.endswith("@example.com") for key, value in params.items()
                            if key.startswith("account_")))

    def test_check_suite_accepts_the_runner_account_params(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "sign-in.wants", "type gate-email $account_a\nwait_until --timeout-ms 100 gate-code-boxes\n")
            suite = suite_of(folder, [{"name": "sign-in", "file": "sign-in.wants", "sign_in": True}])
            without = "\n".join(E2E.check_suite(suite))
            self.assertIn("$account_a", without)
            self.assertEqual(E2E.check_suite(suite, extra_params=E2E.mock_account_params(), accounts="mock"), [])

    def test_mock_mode_allows_exact_runner_code_fixtures_only_in_the_gate_code_box(self):
        params = E2E.mock_account_params()
        fixture = {"op": "type", "target": "gate-code-boxes", "text": "$code_1"}
        self.assertFalse(E2E.is_secret_entry(fixture, params, accounts="mock"))
        self.assertTrue(E2E.is_secret_entry(fixture, params), "bypass mode still refuses the code box")
        for text in ("246810", "${code_1}x", "$code_9", "$account_a", ""):
            with self.subTest(text=text):
                step = {**fixture, "text": text}
                self.assertTrue(E2E.is_secret_entry(step, params, accounts="mock"))
        for target in ("auth-tp-totp", "setup-change-code-cells", "login-password", "x-gate-code-boxes"):
            with self.subTest(target=target):
                step = {**fixture, "target": target}
                self.assertTrue(E2E.is_secret_entry(step, params, accounts="mock"))
        for op in ("set_value", "paste", "key"):
            with self.subTest(op=op):
                step = {**fixture, "op": op}
                self.assertTrue(E2E.is_secret_entry(step, params, accounts="mock"))
        wrong = dict(params)
        wrong["code_1"] = "000000"
        self.assertTrue(E2E.is_secret_entry(fixture, wrong, accounts="mock"))

    def test_the_mock_code_exception_is_pinned_to_the_type_step_schema(self):
        params = E2E.mock_account_params()
        fixture = {"op": "type", "target": "gate-code-boxes", "text": "$code_1", "id": "s1", "needs": [],
                   "screenshot": False, "delivery": "semantic", "expect_fingerprint": 123, "key_delay_ms": 80}
        self.assertFalse(E2E.is_secret_entry(fixture, params, accounts="mock"))
        for extra in ({"value": "000000"}, {"key": "1"}, {"args": {"text": "000000"}}, {"note": "246810"}):
            with self.subTest(extra=extra):
                self.assertTrue(E2E.is_secret_entry({**fixture, **extra}, params, accounts="mock"))
        self.assertTrue(E2E.is_secret_entry({**fixture, "id": "246810"}, params, accounts="mock"))

    def test_mock_mode_allows_the_runner_owner_pin_only_in_the_owner_pin_boxes(self):
        params = E2E.mock_account_params()
        fixture = {"op": "type", "target": "set-pin-first", "text": "$owner_pin"}
        self.assertFalse(E2E.is_secret_entry(fixture, params, accounts="mock"))
        self.assertFalse(E2E.is_secret_entry({**fixture, "target": "setup-admin-pin"}, params, accounts="mock"))
        self.assertTrue(E2E.is_secret_entry(fixture, params), "bypass mode still refuses the PIN box")
        self.assertFalse(E2E.is_secret_entry({**fixture, "target": "owner-lock-pin"}, params, accounts="mock"))
        self.assertFalse(E2E.is_secret_entry({**fixture, "target": "legacy-unlock-pin"}, params, accounts="mock"))
        for target in ("gate-code-boxes", "settings-pin-cells"):
            with self.subTest(target=target):
                self.assertTrue(E2E.is_secret_entry({**fixture, "target": target}, params, accounts="mock"))
        for text in ("1357", "${owner_pin}x", "$code_1", "$account_a", ""):
            with self.subTest(text=text):
                self.assertTrue(E2E.is_secret_entry({**fixture, "text": text}, params, accounts="mock"))
        wrong = dict(params)
        wrong["owner_pin"] = "0000"
        self.assertTrue(E2E.is_secret_entry(fixture, wrong, accounts="mock"))

    def test_mock_mode_allows_the_runner_legacy_pin_only_in_the_legacy_pin_box(self):
        params = E2E.mock_account_params()
        fixture = {"op": "type", "target": "legacy-unlock-pin", "text": "$legacy_pin"}
        self.assertFalse(E2E.is_secret_entry(fixture, params, accounts="mock"))
        # The claimed PIN becomes the owner PIN when none exists yet, so the relaunch tail types it there too.
        self.assertFalse(E2E.is_secret_entry({**fixture, "target": "owner-lock-pin"}, params, accounts="mock"))
        self.assertTrue(E2E.is_secret_entry(fixture, params), "bypass mode still refuses the PIN box")
        self.assertTrue(E2E.is_secret_entry({**fixture, "target": "settings-pin-cells"}, params, accounts="mock"))
        self.assertTrue(E2E.is_secret_entry({**fixture, "text": "2468"}, params, accounts="mock"))
        wrong = dict(params)
        wrong["legacy_pin"] = "0000"
        self.assertTrue(E2E.is_secret_entry(fixture, wrong, accounts="mock"))

    def test_mock_mode_allows_the_runner_legacy_recovery_key_only_in_the_two_key_boxes(self):
        params = E2E.mock_account_params()
        fixture = {"op": "type", "target": "legacy-unlock-recovery", "text": "$legacy_recovery_key"}
        self.assertFalse(E2E.is_secret_entry(fixture, params, accounts="mock"))
        self.assertFalse(E2E.is_secret_entry({**fixture, "target": "first-pin-proof-key"}, params, accounts="mock"))
        self.assertTrue(E2E.is_secret_entry(fixture, params), "bypass mode still refuses the recovery-key box")
        self.assertTrue(E2E.is_secret_entry(fixture, params, accounts="test"),
                        "production-test mode still refuses the recovery-key box")
        for target in ("owner-lock-pin", "legacy-unlock-pin", "gate-code-boxes", "first-pin-proof-reset-code"):
            with self.subTest(target=target):
                self.assertTrue(E2E.is_secret_entry({**fixture, "target": target}, params, accounts="mock"))
        for text in ("AAAA-BBBB-CCCC-DDDD", "$legacy_pin", "$owner_pin", "${legacy_recovery_key}x", ""):
            with self.subTest(text=text):
                self.assertTrue(E2E.is_secret_entry({**fixture, "text": text}, params, accounts="mock"))
        wrong = dict(params)
        wrong["legacy_recovery_key"] = "0000-0000-0000-0000"
        self.assertTrue(E2E.is_secret_entry(fixture, wrong, accounts="mock"))
        for extra in ({"value": "AAAA-BBBB-CCCC-DDDD"}, {"key": "a"}, {"args": {"text": "AAAA-BBBB-CCCC-DDDD"}},
                      {"note": "not a type field"}):
            with self.subTest(extra=extra):
                self.assertTrue(E2E.is_secret_entry({**fixture, **extra}, params, accounts="mock"))

    def test_sign_in_screenshots_stop_after_any_secret_entry(self):
        shot = {"op": "wait_until", "target": "gate-email", "screenshot": True}
        self.assertIsNone(E2E.sign_in_recipe_problem(shot, secret_started=False))
        self.assertEqual(E2E.sign_in_recipe_problem(shot, secret_started=True), "flag 'screenshot'")
        secret = {"op": "type", "target": "gate-email", "text": "1234"}
        names = {"gate-email": "gate-email Enter your PIN textbox"}
        self.assertTrue(E2E.enters_sign_in_secret(secret, names=names))
        problems = E2E.step_problems([shot, secret, shot], {}, "sign-in.wants", {"sign_in": True}, names)
        self.assertEqual(sum("flag 'screenshot'" in problem for problem in problems), 1, problems)

    def test_the_sign_in_secret_latch_includes_the_mock_exceptions(self):
        params = E2E.mock_account_params()
        for fixture in ({"op": "type", "target": "gate-code-boxes", "text": "$code_1"},
                        {"op": "type", "target": "set-pin-first", "text": "$owner_pin"}):
            self.assertFalse(E2E.is_secret_entry(fixture, params, accounts="mock"))
            self.assertTrue(E2E.enters_sign_in_secret(fixture, params), fixture)

    def test_the_first_sign_in_owner_pin_boundary_is_explicit(self):
        self.assertIsNone(E2E.sign_in_recipe_problem({"op": "wait_until", "target": "set-pin-page"}))
        self.assertIsNone(E2E.sign_in_recipe_problem({"op": "type", "target": "set-pin-first", "text": "$owner_pin"}))
        self.assertIsNone(E2E.sign_in_recipe_problem({"op": "type", "target": "set-pin-again", "text": "$owner_pin"}))
        self.assertIsNone(E2E.sign_in_recipe_problem({"op": "click", "target": "set-pin-done"}))
        self.assertEqual(E2E.sign_in_recipe_problem({"op": "type", "target": "set-pin-page", "text": "$owner_pin"}),
                         "node 'set-pin-page'")
        self.assertEqual(E2E.sign_in_recipe_problem({"op": "type", "target": "set-pin-done", "text": "$owner_pin"}),
                         "node 'set-pin-done'")
        self.assertIsNone(E2E.sign_in_recipe_problem({"op": "wait_until", "target": "owner-lock-page"}))
        self.assertIsNone(E2E.sign_in_recipe_problem({"op": "type", "target": "owner-lock-pin", "text": "$owner_pin"}))
        self.assertIsNone(E2E.sign_in_recipe_problem({"op": "click", "target": "auth-owner-pin-return"}))
        self.assertIsNone(E2E.sign_in_recipe_problem({"op": "click", "target": "lock-client-sign-in"}))
        self.assertEqual(E2E.sign_in_recipe_problem({"op": "click", "target": "owner-lock-page"}),
                         "node 'owner-lock-page'")
        self.assertEqual(E2E.sign_in_recipe_problem({"op": "click", "target": "owner-lock-pin"}),
                         "node 'owner-lock-pin'")

    def test_sign_in_wait_until_may_check_visibility_and_absence(self):
        self.assertIsNone(E2E.sign_in_recipe_problem({"op": "wait_until", "target": "setup-solo", "visible": True}))
        self.assertIsNone(E2E.sign_in_recipe_problem({"op": "wait_until", "target": "gate-start", "absent": True}))
        self.assertIsNone(E2E.sign_in_recipe_problem({"op": "wait_until", "target": "setup-solo",
                                                      "tokens": ["setup-solo", "visible=true"]}))
        self.assertIsNone(E2E.sign_in_recipe_problem({"op": "wait_until", "target": "gate-start",
                                                      "tokens": ["gate-start", "--absent"]}))
        self.assertEqual(E2E.sign_in_recipe_problem({"op": "assert", "target": "setup-solo", "visible": True}),
                         "flag 'visible'")

    def test_mock_mode_allows_a_runner_code_with_one_race_key_never_a_joined_literal(self):
        params = E2E.mock_account_params()
        probe = {"op": "type", "target": "gate-code-boxes", "text": "${code_2}22"}
        self.assertFalse(E2E.is_secret_entry(probe, params, accounts="mock"))
        self.assertTrue(E2E.is_secret_entry(probe, params), "bypass mode still refuses the code box")
        self.assertTrue(E2E.is_secret_entry({**probe, "text": "2468112"}, params, accounts="mock"))
        wrong = dict(params)
        wrong["code_2"] = "000000"
        self.assertTrue(E2E.is_secret_entry(probe, wrong, accounts="mock"))

    def test_mock_mode_allows_one_digit_and_erase_in_the_code_boxes_never_a_whole_literal_code(self):
        params = E2E.mock_account_params()
        digit = {"op": "type", "target": "gate-code-boxes", "text": "2"}
        erase = {"op": "key", "target": "gate-code-boxes", "key": "Backspace"}
        key_digit = {"op": "key", "target": "gate-code-boxes", "key": "2"}
        self.assertFalse(E2E.is_secret_entry(digit, params, accounts="mock"))
        self.assertFalse(E2E.is_secret_entry(erase, params, accounts="mock"))
        self.assertFalse(E2E.is_secret_entry(key_digit, params, accounts="mock"))
        self.assertTrue(E2E.is_secret_entry(digit, params), "bypass mode still refuses the code box")
        self.assertTrue(E2E.is_secret_entry({**digit, "text": "246810"}, params, accounts="mock"))
        self.assertTrue(E2E.is_secret_entry({**erase, "key": "a"}, params, accounts="mock"))

    def test_mock_json_sign_in_evidence_may_pace_and_screenshot_observations(self):
        step = {"op": "type", "target": "gate-code-boxes", "text": "$code_1", "key_delay_ms": 120}
        self.assertIsNone(E2E.sign_in_recipe_problem(step, accounts="mock"))
        self.assertEqual(E2E.sign_in_recipe_problem(step), "flag 'key-delay-ms'")
        shot = {"op": "wait_until", "target": "gate-code-said", "name": "wrong", "screenshot": True}
        self.assertIsNone(E2E.sign_in_recipe_problem(shot, accounts="mock"))
        self.assertIsNone(E2E.sign_in_recipe_problem(shot), "screenshots before secret entry are not mock-only")
        self.assertEqual(
            E2E.sign_in_recipe_problem({"op": "type", "target": "gate-code-boxes", "text": "$code_1", "screenshot": True},
                                       accounts="mock"),
            "flag 'screenshot'")

    def test_check_suite_plumbs_the_mock_code_exception_and_bypass_still_refuses(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "sign-in.wants", "type gate-code-boxes $code_1\n")
            suite = suite_of(folder, [{"name": "sign-in", "file": "sign-in.wants", "sign_in": True}])
            bypass = "\n".join(E2E.check_suite(suite, extra_params=E2E.mock_account_params()))
            self.assertIn("code box", bypass)
            self.assertEqual(E2E.check_suite(suite, extra_params=E2E.mock_account_params(), accounts="mock"), [])

    def test_the_check_command_uses_the_mock_code_exception_only_in_mock_mode(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "sign-in.wants", "type gate-code-boxes $code_1\n")
            suite = write(folder, "s.json", json.dumps({"v": 1, "recipes": [
                {"name": "sign-in", "file": "sign-in.wants", "sign_in": True}]}))
            with mock.patch.object(sys, "stdout", io.StringIO()):
                self.assertEqual(E2E.check(str(suite), "missing-gpui-agent", accounts="mock"), 0)
                self.assertEqual(E2E.check(str(suite), "missing-gpui-agent"), 1)

    def test_check_infers_mock_mode_for_a_mock_pin_suite_and_a_plain_pin_suite_still_fails(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "owner-return.wants", "type owner-lock-pin $owner_pin\n")
            plain_entry = {"name": "owner-return", "file": "owner-return.wants", "sign_in": True}
            mock_entry = {**plain_entry, "accounts": "mock"}
            mock_suite = write(folder, "mock.json", json.dumps({
                "v": 1, "params": {"owner_pin": "1357"}, "recipes": [mock_entry]}))
            plain_suite = write(folder, "plain.json", json.dumps({
                "v": 1, "params": {"owner_pin": "1357"}, "recipes": [plain_entry]}))
            with mock.patch.object(sys, "stdout", io.StringIO()):
                self.assertEqual(E2E.check(str(mock_suite), "missing-gpui-agent"), 0)
                self.assertEqual(E2E.check(str(plain_suite), "missing-gpui-agent"), 1)

    def test_only_meaningful_suite_level_values_mark_a_static_check_as_mock(self):
        base = {"v": 1, "recipes": [{"name": "one", "file": "one.wants"}]}
        self.assertFalse(E2E.suite_needs_mock_accounts(base))
        for key, value in (("accounts", "mock"), ("plant", "solo-fixture"), ("mock_relay", True),
                           ("runner_mock_relay", True), ("mock_counts", {"ticket_posts": 0, "submission_posts": 0})):
            with self.subTest(key=key):
                self.assertTrue(E2E.suite_needs_mock_accounts({**base, key: value}))
        for key, value in (("mock_seed_tins", [["account-a@example.com", "123456789", "SEEDED"]]),
                           ("mock_approve_added_tins", True), ("runner_mock_relay_failure", "none")):
            with self.subTest(key=key, value=value):
                self.assertFalse(E2E.suite_needs_mock_accounts({**base, key: value}))
        for key, value in (("accounts", None), ("accounts", []), ("plant", None), ("plant", ""),
                           ("mock_relay", None), ("mock_relay", False), ("runner_mock_relay", None),
                           ("runner_mock_relay", False), ("mock_counts", None), ("mock_counts", {})):
            with self.subTest(key=key, value=value):
                self.assertFalse(E2E.suite_needs_mock_accounts({**base, key: value}))
        for key in ("accounts", "needs_accounts"):
            with self.subTest(entry_key=key):
                suite = {"v": 1, "recipes": [{"name": "one", "file": "one.wants", key: "mock"}]}
                self.assertFalse(E2E.suite_needs_mock_accounts(suite))
                self.assertEqual(E2E.entry_check_accounts(suite, suite["recipes"][0]), "mock")

    def test_one_mock_entry_does_not_relax_a_plain_entry_in_the_same_suite(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "plain-code.wants", "type gate-code-boxes $code_1\n")
            write(folder, "mock-boundary.wants", "wait_until --timeout-ms 100 gate-code-boxes\n")
            suite = write(folder, "mixed.json", json.dumps({"v": 1, "params": {"code_1": "246810"}, "recipes": [
                {"name": "plain-code", "file": "plain-code.wants", "sign_in": True},
                {"name": "mock-boundary", "file": "mock-boundary.wants", "sign_in": True, "accounts": "mock"}]}))
            out = io.StringIO()
            with mock.patch.object(sys, "stdout", out):
                self.assertEqual(E2E.check(str(suite), "missing-gpui-agent"), 1)
            self.assertIn("plain-code", out.getvalue())
            self.assertIn("never a password, PIN, passcode, secret, token, code box", out.getvalue())

    def test_an_owner_pin_typed_in_smoke_sign_up_fails_check(self):
        source = ROOT / "agent-recipes" / "e2e"
        with tempfile.TemporaryDirectory() as folder:
            shutil.copytree(source, Path(folder) / "e2e")
            copied = Path(folder) / "e2e"
            (Path(folder) / "ui").mkdir()
            shutil.copy2(ROOT / "agent-recipes" / "ui" / "ui-navigate-app.wants", Path(folder) / "ui")
            sign_up = copied / "sign-up.wants"
            sign_up.write_text(sign_up.read_text(encoding="utf-8") + "type set-pin-first $owner_pin\n",
                               encoding="utf-8")
            out = io.StringIO()
            with mock.patch.object(sys, "stdout", out):
                self.assertEqual(E2E.check(str(copied / "smoke.json"), "missing-gpui-agent"), 1)
            self.assertNotIn("does not exist", out.getvalue())
            self.assertIn("sign-up", out.getvalue())
            self.assertIn("never a password, PIN, passcode, secret, token, code box", out.getvalue())

    def test_check_smoke_in_test_mode_skips_mock_only_entries(self):
        suite = ROOT / "agent-recipes" / "e2e" / "smoke.json"
        out = io.StringIO()
        with mock.patch.object(sys, "stdout", out):
            self.assertEqual(E2E.check(str(suite), "missing-gpui-agent", accounts="test"), 0)
        self.assertIn("0 problem(s)", out.getvalue())

    def test_entries_restricted_to_test_are_judged_with_the_gate_email_rule(self):
        suite = {"v": 1, "recipes": [{"name": "one", "file": "one.wants"}]}
        for modes in ("test", ["mock", "test"]):
            with self.subTest(modes=modes):
                entry = {"name": "one", "file": "one.wants", "accounts": modes}
                self.assertEqual(E2E.entry_check_accounts(suite, entry), "test")
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "sign-in.wants", "type gate-email other@example.com\n")
            suite_path = write(folder, "test-mode.json", json.dumps({"v": 1, "recipes": [
                {"name": "sign-in", "file": "sign-in.wants", "sign_in": True, "accounts": ["mock", "test"]}]}))
            loaded = E2E.load_suite(str(suite_path))
            problems = "\n".join(E2E.check_suite(loaded, infer_entry_modes=True))
            self.assertIn("--accounts test signs in only as jane@buwiz.com", problems)

    def test_needs_accounts_test_forms_are_judged_with_the_gate_email_rule(self):
        suite = {"v": 1, "recipes": [{"name": "one", "file": "one.wants"}]}
        for modes in ("test", ["mock", "test"]):
            with self.subTest(modes=modes):
                entry = {"name": "one", "file": "one.wants", "needs_accounts": modes}
                self.assertEqual(E2E.entry_check_accounts(suite, entry), "test")

    def test_suite_level_needs_accounts_is_an_error(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "one.wants", "wait_until --timeout-ms 100 gate-root\n")
            suite = suite_of(folder, [{"name": "one", "file": "one.wants"}])
            problems = "\n".join(E2E.check_suite({**suite, "needs_accounts": "mock"}))
            self.assertIn('suite "needs_accounts" belongs to a recipe entry', problems)

    def test_a_bad_accounts_list_is_the_validation_error_not_a_crash(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "one.wants", "wait_until --timeout-ms 100 gate-root\n")
            suite = write(folder, "bad.json", json.dumps({"v": 1, "recipes": [
                {"name": "one", "file": "one.wants", "accounts": ["mock", 1]}]}))
            loaded = E2E.load_suite(str(suite))
            problems = "\n".join(E2E.check_suite(loaded))
            self.assertIn("accounts names an unknown accounts mode", problems)
            err = io.StringIO()
            with mock.patch.object(sys, "stderr", err):
                code = E2E.main(["macos", str(suite), "--accounts", "bypass", "--no-launch"])
            self.assertEqual(code, 2)
            self.assertIn("accounts names an unknown accounts mode", err.getvalue())

    def test_check_in_test_mode_reports_a_mock_suite_in_one_line(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "one.wants", "wait_until --timeout-ms 100 gate-root\n")
            suite = write(folder, "mock-only.json", json.dumps({"v": 1, "accounts": "mock", "recipes": [
                {"name": "one", "file": "one.wants"}]}))
            out = io.StringIO()
            with mock.patch.object(sys, "stdout", out):
                self.assertEqual(E2E.check(str(suite), "missing-gpui-agent", accounts="test"), 0)
            self.assertIn("cannot run in --accounts test", out.getvalue())
            self.assertIn("0 problem(s)", out.getvalue())
            self.assertNotIn("FAIL", out.getvalue())

    def test_check_in_test_mode_validates_a_planted_mock_suite_as_mock(self):
        suite = ROOT / "agent-recipes" / "e2e" / "lock-close-reopen-mock.json"
        out = io.StringIO()
        with mock.patch.object(sys, "stdout", out):
            self.assertEqual(E2E.check(str(suite), "missing-gpui-agent", accounts="test"), 0)
        self.assertIn("cannot run in --accounts test: it needs --accounts mock", out.getvalue())
        self.assertIn("0 problem(s)", out.getvalue())
        self.assertNotIn("FAIL", out.getvalue())

    def test_check_in_test_mode_still_fails_a_mock_suite_with_a_real_problem(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "one.wants", "wait_until --timeout-ms 100 gate-root\n")
            suite = write(folder, "mock-only.json", json.dumps({"v": 1, "accounts": "mock", "recipes": [
                {"name": "one", "file": "one.wants", "needs_accounts": ["mock", 7]}]}))
            out = io.StringIO()
            with mock.patch.object(sys, "stdout", out):
                self.assertEqual(E2E.check(str(suite), "missing-gpui-agent", accounts="test"), 1)
            self.assertIn("cannot run in --accounts test", out.getvalue())
            self.assertIn("FAIL", out.getvalue())
            self.assertIn("needs_accounts is one of bypass, mock, test", out.getvalue())
            self.assertIn("1 problem(s)", out.getvalue())

    def test_a_run_with_every_proof_entry_skipped_fails(self):
        suite = {"recipes": [
            {"name": "sign-in-mock-fresh", "sign_in": True, "accounts": "mock"},
            {"name": "runner-step", "runner": "await_mock_relay"},
            {"name": "proof-a", "accounts": "mock"},
            {"name": "proof-b"},
        ]}
        skipped = [
            {"name": "sign-in-mock-fresh", "status": "skipped"},
            {"name": "proof-a", "status": "skipped"},
            {"name": "proof-b", "status": "skipped"},
        ]
        self.assertTrue(E2E.run_proved_nothing(skipped, suite))
        one_ran = skipped + [{"name": "proof-b", "status": "pass"}]
        self.assertFalse(E2E.run_proved_nothing(
            [{"name": "proof-b", "status": "pass"}] + skipped[:2], suite))
        self.assertFalse(E2E.run_proved_nothing(one_ran, suite))
        failed_counts_as_proven = [{"name": "proof-a", "status": "fail"}]
        self.assertFalse(E2E.run_proved_nothing(failed_counts_as_proven, suite))
        no_proof_entries = [{"name": "sign-in-mock-fresh", "status": "pass"}]
        self.assertFalse(E2E.run_proved_nothing(no_proof_entries, suite))
        self.assertTrue(E2E.run_proved_nothing(skipped, suite, only=["proof-a"]))

    def test_suite_level_accounts_mode_values_validate(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "one.wants", "wait_until --timeout-ms 100 gate-root\n")
            suite = suite_of(folder, [{"name": "one", "file": "one.wants"}])
            for value in ("mock", "test", ["bypass", "mock"]):
                with self.subTest(value=value):
                    self.assertEqual(E2E.check_suite({**suite, "accounts": value}), [])
            for value in ("production", "", [], ["mock", "production"]):
                with self.subTest(value=value):
                    problems = "\n".join(E2E.check_suite({**suite, "accounts": value}))
                    self.assertIn('suite "accounts" is one of bypass, mock, test', problems)

    def test_smoke_real_prelaunch_check_passes_in_bypass(self):
        suite = E2E.load_suite("smoke")
        self.assertEqual(E2E.check_suite(suite, feature_check=None, extra_params={}, accounts="bypass"), [])

    def test_bypass_refuses_when_every_entry_selected_after_only_is_mock_only(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "mock-only.wants", "wait_until --timeout-ms 100 gate-code-boxes\n")
            write(folder, "plain.wants", "wait_until --timeout-ms 100 frame\n")
            suite = write(folder, "selected.json", json.dumps({"v": 1, "recipes": [
                {"name": "mock-a", "file": "mock-only.wants", "accounts": "mock", "sign_in": True},
                {"name": "mock-b", "file": "mock-only.wants", "accounts": "mock", "sign_in": True},
                {"name": "plain", "file": "plain.wants"}]}))
            loaded = E2E.load_suite(str(suite))
            self.assertEqual(E2E.selected_accounts_skips(loaded, "bypass"), [])
            self.assertEqual(len(E2E.selected_accounts_skips(loaded, "bypass", only=["mock-a", "mock-b"])), 2)
            err = io.StringIO()
            with mock.patch.object(sys, "stderr", err):
                code = E2E.main(["macos", str(suite), "--accounts", "bypass", "--no-launch",
                                 "--only", "mock-a", "--only", "mock-b"])
            self.assertEqual(code, 2)
            self.assertIn("every selected entry would be skipped in --accounts bypass", err.getvalue())
            self.assertIn("mock-a: needs --accounts mock", err.getvalue())

    def test_a_mock_only_suite_refuses_a_bypass_run_before_launch(self):
        suite = ROOT / "agent-recipes" / "e2e" / "android-device-proofs-suite.json"
        err = io.StringIO()
        with mock.patch.object(sys, "stderr", err):
            code = E2E.main(["macos", str(suite), "--accounts", "bypass", "--no-launch"])
        self.assertEqual(code, 2)
        self.assertIn("the suite cannot run in --accounts bypass: it needs --accounts mock", err.getvalue())

    def test_sign_in_clear_race_is_checked_in_its_mock_mode(self):
        suite = E2E.load_suite(str(ROOT / "agent-recipes" / "e2e" / "sign-in-clear-race.json"))
        entry = suite["recipes"][0]
        self.assertEqual(E2E.entry_check_accounts(suite, entry), "mock")
        self.assertEqual(E2E.check_suite(suite, extra_params=E2E.mock_account_params(), infer_entry_modes=True), [])

    def test_runner_account_params_win_over_suite_and_entry_values(self):
        context = {"params": {**E2E.mock_account_params(), "out": "/evidence/run"}}
        suite = {"params": {"account_a": "real@example.net", "tin": "12345678800000", "out": "$out"}}
        entry = {"set": {"account_b": "real@example.net"}}
        params = E2E.recipe_params(suite, entry, context)
        self.assertEqual(params["account_a"], "account-a@example.com")
        self.assertEqual(params["account_b"], "account-b@example.com")
        self.assertEqual(params["tin"], "12345678800000")
        self.assertEqual(params["out"], "/evidence/run")

    def test_android_points_at_the_mock_the_scripts_way_and_cleans_up(self):
        class Done:
            returncode = 0
            stdout = ""
            stderr = ""

        calls = []

        def run(command, **kwargs):
            calls.append(command)
            return Done()

        log = E2E.RunLog(None, echo=False)
        with mock.patch.object(E2E, "android_adb", return_value="adb"), \
                mock.patch.object(E2E.subprocess, "run", side_effect=run):
            self.assertEqual(E2E.android_mock_reverse({"ANDROID_SERIAL": "emulator-5554"}, log),
                             ("adb", "emulator-5554"))
            E2E.remove_android_mock_reverse(("adb", "emulator-5554"), log)
        self.assertEqual(calls, [
            ["adb", "-s", "emulator-5554", "reverse", "--list"],
            ["adb", "-s", "emulator-5554", "reverse", "tcp:3008", "tcp:3008"],
            ["adb", "-s", "emulator-5554", "reverse", "--remove", "tcp:3008"],
        ])

    def test_an_existing_android_reverse_is_refused_not_clobbered(self):
        class Done:
            returncode = 0
            stdout = "List of all reverse connections:\n    tcp:3008 tcp:3008\n"
            stderr = ""

        calls = []

        def run(command, **kwargs):
            calls.append(command)
            return Done()

        log = E2E.RunLog(None, echo=False)
        with mock.patch.object(E2E, "android_adb", return_value="adb"), \
                mock.patch.object(E2E.subprocess, "run", side_effect=run), \
                self.assertRaises(E2E.SuiteError) as raised:
            E2E.android_mock_reverse({"ANDROID_SERIAL": "emulator-5554"}, log)
        self.assertIn("already exists", str(raised.exception))
        self.assertEqual(calls, [["adb", "-s", "emulator-5554", "reverse", "--list"]])

    def test_an_android_reverse_failure_is_loud(self):
        class Done:
            returncode = 1
            stderr = "closed"

        log = E2E.RunLog(None, echo=False)
        with mock.patch.object(E2E, "android_adb", return_value="adb"), \
                mock.patch.object(E2E.subprocess, "run", return_value=Done()), \
                self.assertRaises(E2E.SuiteError) as raised:
            E2E.android_mock_reverse({"ANDROID_SERIAL": "emulator-5554"}, log)
        self.assertIn("adb reverse", str(raised.exception))

    def test_assert_and_wait_until_use_the_drivers_target_spellings(self):
        cases = (
            ("assert gate-root", "gate-root"),
            ("assert --id gate-root", "gate-root"),
            ("assert --target gate-root", "gate-root"),
            ("assert id=gate-root", "gate-root"),
            ("assert target=gate-root", "gate-root"),
            ("assert --name Root --visible true target=gate-root", "gate-root"),
            ("wait_until --timeout-ms 100 gate-root", "gate-root"),
            ("wait_until --timeout-ms 100 --target gate-root", "gate-root"),
            ("wait_until timeout_ms=100 id=gate-root --exists false", "gate-root"),
        )
        with tempfile.TemporaryDirectory() as folder:
            for number, (line, target) in enumerate(cases):
                with self.subTest(line=line):
                    path = write(folder, f"a{number}.wants", line + "\n")
                    self.assertEqual(E2E.recipe_steps(path)[0].get("target"), target)

    def test_sign_in_assert_and_wait_until_target_spellings_cannot_escape_the_allowlist(self):
        spellings = ("assert --id home", "assert --target home", "assert id=home", "assert target=home",
                     "wait_until --timeout-ms 100 --target home", "wait_until timeout_ms=100 id=home")
        with tempfile.TemporaryDirectory() as folder:
            for number, line in enumerate(spellings):
                with self.subTest(line=line):
                    path = write(folder, f"bad{number}.wants", line + "\n")
                    step = E2E.recipe_steps(path)[0]
                    self.assertEqual(E2E.sign_in_recipe_problem(step), "node 'home'")

    def test_the_first_run_setup_allow_list_is_explicit_and_excludes_the_writing_controls(self):
        for target in E2E.SIGN_IN_SETUP_CONTAINERS:
            with self.subTest(target=target):
                self.assertIsNone(E2E.sign_in_recipe_problem({"op": "assert", "target": target}))
                self.assertEqual(E2E.sign_in_recipe_problem({"op": "click", "target": target}), f"node {target!r}")
        for target in E2E.SIGN_IN_SETUP_ACTING_IDS:
            with self.subTest(target=target):
                self.assertIsNone(E2E.sign_in_recipe_problem({"op": "click", "target": target}))
        for target in E2E.SIGN_IN_SETUP_FORBIDDEN_IDS:
            with self.subTest(target=target):
                self.assertEqual(E2E.sign_in_recipe_problem({"op": "click", "target": target}), f"node {target!r}")

    def test_the_mock_sign_in_boundary_allows_only_the_non_secret_solo_choice(self):
        self.assertIsNone(E2E.sign_in_recipe_problem({"op": "click", "target": "setup-solo"}))
        self.assertIsNone(E2E.sign_in_recipe_problem({"op": "press", "target": "setup-solo"}))
        self.assertEqual(E2E.sign_in_recipe_problem({"op": "type", "target": "setup-solo", "text": "x"}),
                         "node 'setup-solo'")

    def test_the_mock_sign_in_recipe_uses_the_runner_code_and_answers_first_run_setup(self):
        steps = E2E.recipe_steps(E2E.ROOT / "agent-recipes" / "e2e" / "sign-in-mock.wants")
        typed = [(step.get("target"), step.get("text")) for step in steps if step.get("op") == "type"]
        self.assertIn(("gate-email", "$account_a"), typed)
        self.assertIn(("gate-code-boxes", "$code_1"), typed)
        clicks = [step.get("target") for step in steps if step.get("op") in ("click", "press")]
        self.assertIn("setup-solo", clicks)
        waits = [step.get("target") for step in steps if step.get("op") == "wait_until"]
        self.assertIn("frame", waits)

    def test_the_sign_out_mock_suite_is_statically_runnable_in_mock_mode(self):
        suite = E2E.load_suite("sign-out-mock")
        problems = E2E.check_suite(suite, extra_params=E2E.mock_account_params(), accounts="mock")
        self.assertEqual(problems, [])

    def test_needs_accounts_skips_a_recipe_outside_its_mode(self):
        entry = {"name": "account", "file": "account.wants", "needs_accounts": "mock"}
        base = {"target": "macos", "form_factor": "desktop", "cli_version": "0.5.0", "features": []}
        for accounts in ("bypass", "test"):
            file, note, status = E2E.plan_entry(entry, {}, {**base, "accounts": accounts})
            self.assertEqual((file, status), (None, "skipped"), accounts)
            self.assertEqual(note, "needs --accounts mock", accounts)
        self.assertEqual(E2E.plan_entry(entry, {}, {**base, "accounts": "mock"}),
                         ("account.wants", None, None))
        bad = {"v": 1, "_dir": ROOT, "recipes": [{"name": "x", "file": "x.wants", "needs_accounts": "production"}]}
        self.assertTrue(any("needs_accounts" in problem for problem in E2E.check_suite(bad, feature_check=None)))

    def test_smoke_sign_out_is_the_mock_buwiz_sign_out_with_asserted_presses(self):
        suite = E2E.load_suite("smoke")
        entry = next(item for item in suite["recipes"] if item["name"] == "sign-out")
        self.assertEqual(entry.get("needs_accounts"), ["mock", "test"])
        self.assertNotIn("known_gap", entry)
        self.assertNotIn("may_scroll", entry)
        self.assertEqual((entry.get("desktop"), entry.get("phone"), entry.get("linux")),
                         ("sign-out-mock-desktop.wants", "sign-out-mock-phone.wants", "sign-out-mock-phone.wants"))
        for file in (entry["desktop"], entry["phone"]):
            steps = E2E.recipe_steps(suite["_dir"] / file)
            targets = [step.get("target") for step in steps]
            self.assertNotIn("menu-logout", targets, file)
            self.assertNotIn("nb-menu-logout", targets, file)
            for index, step in enumerate(steps):
                if step.get("op") in ("click", "press"):
                    later = steps[index + 1:]
                    self.assertTrue(any(next_step.get("op") in ("wait_until", "assert") for next_step in later),
                                    (file, step))
            self.assertEqual((steps[-2].get("op"), steps[-2].get("target")), ("wait_until", "gate-start"), file)
            self.assertEqual((steps[-1].get("op"), steps[-1].get("target")), ("wait_until", "locked-screen"), file)
        base = {"target": "macos", "form_factor": "desktop", "cli_version": "0.5.0", "features": []}
        for accounts, expected in (("mock", entry["desktop"]), ("test", entry["desktop"])):
            self.assertEqual(E2E.plan_entry(entry, {}, {**base, "accounts": accounts}), (expected, None, None))

    def test_the_mock_sign_out_recipe_signs_out_of_buwiz_not_the_local_admin_session(self):
        suite = E2E.load_suite("sign-out-mock")
        entry = next(item for item in suite["recipes"] if item["name"] == "sign-out-mock")
        files = {entry.get("desktop"), entry.get("phone"), entry.get("file")}
        self.assertNotIn("sign-out.wants", files)
        steps = []
        for file in sorted(filter(None, files)):
            steps += E2E.recipe_steps(E2E.ROOT / "agent-recipes" / "e2e" / file)
        desktop = E2E.recipe_steps(E2E.ROOT / "agent-recipes" / "e2e" / entry["desktop"])
        phone = E2E.recipe_steps(E2E.ROOT / "agent-recipes" / "e2e" / entry["phone"])
        self.assertEqual([step.get("target") for step in desktop],
                         ["account-row", "menu-account", "menu-account", "settings-nav-account", "settings-nav-account",
                          "settings-account-sign-out", "settings-account-sign-out", "settings-sign-out-yes",
                          "settings-sign-out-yes", "gate-start", "locked-screen"])
        self.assertEqual([step.get("target") for step in phone],
                         ["nb-avatar", "nb-menu-settings", "nb-menu-settings", "settings-nav-account",
                          "settings-nav-account", "settings-account-sign-out", "settings-account-sign-out",
                          "settings-sign-out-yes", "settings-sign-out-yes", "gate-start", "locked-screen"])
        targets = [step.get("target") for step in steps]
        self.assertNotIn("menu-logout", targets)
        self.assertNotIn("nb-menu-logout", targets)

    def test_bypass_and_mock_launches_strip_and_guard_the_verification_code(self):
        source = {E2E.VERIFICATION_CODE_ENV: "135790"}
        for accounts in ("bypass", "mock"):
            with self.subTest(accounts=accounts):
                env = E2E.launch_env(source, "tok", "127.0.0.1:1", accounts=accounts)
                self.assertNotIn(E2E.VERIFICATION_CODE_ENV, env)
                self.assertIn(E2E.VERIFICATION_CODE_ENV, E2E.dotenv_skip_keys(env.get(E2E.DOTENV_SKIP)))

    def test_a_sign_in_recipe_still_refuses_to_type_every_forbidden_pin_or_secret_control(self):
        for target in E2E.SIGN_IN_SETUP_FORBIDDEN_IDS + ("setup-admin-pin", "setup-change-newpin-cells",
                                                         "auth-tp-pin", "adminotp-box"):
            with self.subTest(target=target):
                step = {"op": "type", "target": target, "text": "0000"}
                problems = E2E.step_problems([step], {}, "x.wants", {"sign_in": True})
                self.assertTrue(problems, target)

    def test_a_literal_dollar_does_not_skip_the_sign_in_prefix_check(self):
        self.assertEqual(E2E.sign_in_recipe_problem({"op": "click", "target": "home$"}), "node 'home$'")
        self.assertEqual(E2E.sign_in_recipe_problem({"op": "click", "target": "home$$"}), "node 'home$'")
        self.assertIsNone(E2E.sign_in_recipe_problem({"op": "click", "target": "$resolved_later"}))

    def test_a_sign_in_recipe_keeps_the_send_step_check(self):
        problems = E2E.step_problems([{"op": "click", "target": "fp-queue"}], {}, "x.wants", {"sign_in": True})
        self.assertTrue(any("a send step" in problem for problem in problems), problems)

    def test_a_mock_send_step_uses_the_rooms_database_proof_instead_of_database_test(self):
        entry = {"name": "queue", "file": "q.wants", "send": True}
        context = {"target": "macos", "form_factor": "desktop", "features": [], "cli_version": "0.5.0",
                   "allow_send": True, "env": {"EBIR_TEST_ENV": "1", "BIR_SFTP_DRY_RUN": "1"},
                   "accounts": "mock", "database": None, "rooms_database_proven": False}
        self.assertEqual(E2E.plan_entry(entry, {}, context)[2], "refused")
        context["rooms_database_proven"] = True
        self.assertIsNone(E2E.plan_entry(entry, {}, context)[2])

    @mock.patch.dict(os.environ, clean_env(), clear=True)
    def test_a_mock_send_recipe_is_feature_checked_after_the_rooms_proof(self):
        recipe = {"v": 1, "name": "queue", "steps": [
            {"id": "send", "op": "press", "target": "fp-queue", "within": {"x": 1, "y": 1}},
        ]}
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            write(folder, "queue.json", json.dumps(recipe))
            suite = write(folder, "s.json", json.dumps({"v": 1, "recipes": [
                {"name": "queue", "file": "queue.json", "send": True}]}))
            args = E2E.parse_args(["macos", str(suite), "--accounts", "mock", "--allow-send",
                                   "--out", str(folder / "out")])

            class AliveProcess:
                def poll(self):
                    return None

            class FakeAgent:
                def __init__(self, *args, **kwargs):
                    pass

                def hello(self):
                    return {"ready": True, "platform": "desktop", "features": ["press"]}

                def snapshot(self):
                    return {"tree": {"nodes": [{"id": "gate-root", "role": "group"}]}}

            real_database = E2E.default_database

            def database(target, stamp, accounts="bypass"):
                return real_database(target, stamp, accounts=accounts, home=folder / "home", unique="test")

            def launch(target, db, env, out, log, just):
                device = Path(env["BIR_DEVICE_DIR"])
                marker = {"device_dir": str(device.resolve()), "rooms": True, "pid": os.getpid(), "seam": 1}
                (device / E2E.DEVICE_MARKER_NAME).write_text(json.dumps(marker), encoding="utf-8")
                room = device / "rooms" / "room"
                room.mkdir(parents=True, exist_ok=True)
                (room / "bir_data.db").write_text("db", encoding="utf-8")
                return AliveProcess()

            with mock.patch.object(E2E, "port_answers", return_value=False), \
                    mock.patch.object(E2E, "default_database", side_effect=database), \
                    mock.patch.object(E2E, "start_mock_account", return_value=AliveProcess()), \
                    mock.patch.object(E2E, "sign_in_mock_account", return_value={"name": "sign-in-mock", "status": "pass", "ms": 0}), \
                    mock.patch.object(E2E, "launch", side_effect=launch), \
                    mock.patch.object(E2E, "Agent", FakeAgent), \
                    mock.patch.object(E2E, "installed_cli_version", return_value="0.5.0"), \
                    mock.patch.object(E2E, "git_head", return_value="test"), \
                    mock.patch.object(E2E, "mock_layout_is_proven", return_value=True), \
                    mock.patch.object(E2E, "run_entry", return_value={"name": "queue", "status": "pass", "ms": 0}) as run_entry, \
                    mock.patch.object(E2E, "stop"), mock.patch.object(E2E, "stop_mock_account"):
                with self.assertRaises(E2E.SuiteError) as raised:
                    E2E.run(args)
            self.assertIn("press_within", str(raised.exception))
            run_entry.assert_not_called()

    def test_mock_launch_env_sets_both_device_dir_and_a_database_inside_it(self):
        with tempfile.TemporaryDirectory() as folder:
            device = Path(folder).resolve() / "device"
            database = device / "bir_data.db"
            env = E2E.launch_env({"PATH": "/bin", "BIR_DATABASE_PATH": "/real/bir_data.db"}, "tok", "127.0.0.1:1",
                                 accounts="mock", device_dir=device, database_path=database)
            self.assertEqual(env["BIR_DEVICE_DIR"], str(device))
            self.assertEqual(env["BIR_DATABASE_PATH"], str(database))
            self.assertEqual(env["BIR_AUTH_BYPASS"], "0")
        env = E2E.launch_env({"PATH": "/bin", "BIR_DEVICE_DIR": "/elsewhere"}, "tok", "127.0.0.1:1")
        self.assertNotIn("BIR_DEVICE_DIR", env)

    def test_mock_launch_env_refuses_a_relative_or_outside_device_layout(self):
        with tempfile.TemporaryDirectory() as folder:
            device = Path(folder).resolve() / "device"
            for device_dir, database in ((Path("relative-device"), Path("relative-device/bir_data.db")),
                                         (device, Path(folder).resolve() / "outside.db")):
                with self.subTest(device_dir=device_dir, database=database):
                    with self.assertRaises(E2E.SuiteError):
                        E2E.launch_env({"PATH": "/bin"}, "tok", "127.0.0.1:1", accounts="mock",
                                       device_dir=device_dir, database_path=database)

    def test_platform_default_data_dirs_follow_the_platform_sources(self):
        home = Path(tempfile.gettempdir()).resolve() / "e2e-test-platform-home"
        self.assertEqual(E2E.platform_default_data_dir("macos", {}, home), home / "Library" / "Application Support" / "dev.goldcoders.bir")
        self.assertEqual(E2E.platform_default_data_dir("ios", {}, home), home / "Library" / "Application Support" / "dev.goldcoders.bir")
        self.assertEqual(E2E.platform_default_data_dir("linux", {}, home), home / ".local" / "share" / "dev.goldcoders.bir")
        xdg = Path(tempfile.gettempdir()).resolve() / "xdg"
        self.assertEqual(E2E.platform_default_data_dir("linux", {"XDG_DATA_HOME": str(xdg)}, home),
                         xdg / "dev.goldcoders.bir")
        self.assertEqual(E2E.platform_default_data_dir("linux", {"XDG_DATA_HOME": "relative"}, home), home / ".local" / "share" / "dev.goldcoders.bir")
        self.assertEqual(E2E.platform_default_data_dir("windows", {"LOCALAPPDATA": "C:\\Local"}, home), Path("C:\\Local/dev.goldcoders.bir"))
        self.assertEqual(E2E.platform_default_data_dir("windows", {}, home), home / "AppData" / "Local" / "dev.goldcoders.bir")
        android = E2E.platform_default_data_dir("android", {}, home)
        self.assertEqual(android, PurePosixPath("/data/data/dev.goldcoders.bir/files/nsh/dev.goldcoders.bir"))
        self.assertIsInstance(android, PurePosixPath)
        self.assertNotIsInstance(android, Path)

    def test_the_rooms_layout_proof_requires_the_seam_and_the_per_run_folder(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder).resolve()
            default = folder / "platform-default"
            good = {"device_dir": str(folder), "rooms_mode": True}
            self.assertIsNone(E2E.mock_layout_problem(good, folder, default))
            for bad, missing in (({}, "device_dir"), ({"device_dir": str(folder)}, "rooms_mode"),
                                 ({"device_dir": str(folder), "rooms_mode": False}, "rooms_mode")):
                with self.subTest(bad=bad):
                    self.assertIn(missing, E2E.mock_layout_problem(bad, folder, default) or "")
            self.assertIn("outside", E2E.mock_layout_problem({"device_dir": str(folder.parent), "rooms_mode": True},
                                                             folder, default) or "")
            self.assertIn("default data folder", E2E.mock_layout_problem({"device_dir": str(default),
                                                                          "rooms_mode": True}, folder, default) or "")
            self.assertIn("database_path", E2E.mock_layout_problem(good, folder, default, need_database=True) or "")
            room = folder / "rooms" / "a"
            room.mkdir(parents=True)
            (room / "bir_data.db").write_text("db", encoding="utf-8")
            inside = {**good, "database_path": str(room / "bir_data.db")}
            self.assertIsNone(E2E.mock_layout_problem(inside, folder, default, need_database=True))
            outside = {**good, "database_path": str(folder.parent / "bir_data.db")}
            self.assertIn("database", E2E.mock_layout_problem(outside, folder, default, need_database=True) or "")

    def test_the_database_proof_refuses_a_single_room_database(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder).resolve()
            good = {"device_dir": str(folder), "rooms_mode": True}
            for relative in ("bir_data.db", "rooms/bir_data.db", "rooms/room/other.db",
                             "rooms/room/nested/bir_data.db"):
                with self.subTest(relative=relative):
                    path = folder.joinpath(*relative.split("/"))
                    path.parent.mkdir(parents=True, exist_ok=True)
                    path.write_text("db", encoding="utf-8")
                    problem = E2E.mock_layout_problem({**good, "database_path": str(path)}, folder,
                                                      need_database=True)
                    self.assertIsNotNone(problem, relative)
                    self.assertIn("single-room", problem)
            missing = folder / "rooms" / "room" / "bir_data.db"
            missing.parent.mkdir(parents=True, exist_ok=True)
            problem = E2E.mock_layout_problem({**good, "database_path": str(missing)}, folder, need_database=True)
            self.assertIsNotNone(problem)
            self.assertIn("does not exist", problem)
            missing.write_text("db", encoding="utf-8")
            self.assertIsNone(E2E.mock_layout_problem({**good, "database_path": str(missing)}, folder,
                                                      need_database=True))

    def test_a_suite_plant_entry_is_mock_only_and_names_the_legacy_fixture_generator(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "x.wants", "click gate-root\n")
            for plant, accounts, expected in (
                ("legacy-fixture", "bypass", "without mock"),
                ("other-generator", "mock", "legacy-fixture"),
                ("legacy-fixture", "mock", None),
                ("legacy-fixture-locked", "mock", None),
                ("released-v020-lock", "mock", None),
                ("locked-recovery-fixture", "mock", None),
            ):
                with self.subTest(plant=plant, accounts=accounts):
                    suite = suite_of(folder, [{"name": "x", "file": "x.wants", "sign_in": True}])
                    suite["plant"] = plant
                    problems = "\n".join(E2E.check_suite(suite, accounts=accounts))
                    if expected is None:
                        self.assertNotIn('suite "plant"', problems)
                    else:
                        self.assertIn(expected, problems)

    def test_planting_the_legacy_fixture_on_android_pushes_the_database_to_the_device(self):
        """An Android device-path run folder cannot be written by the host binary: the fixture is generated in a
        host staging folder and then written device-side through adb run-as, at exactly the run path."""
        calls = []

        def run(command, input=None, **kwargs):
            command = list(map(str, command))
            if command[:2] == ["just", "legacy-fixture"]:
                from pathlib import Path as P
                P(command[2]).parent.mkdir(parents=True, exist_ok=True)
                P(command[2]).write_bytes(b"fixture-bytes")
            calls.append((command, input))
            return subprocess.CompletedProcess(command, 0, "", "")

        folder = "/data/data/dev.goldcoders.bir/files/nsh/dev.goldcoders.bir/test-data/e2e-android-x"
        log = E2E.RunLog(None, echo=False)
        with mock.patch.object(E2E, "just_has_recipe", return_value=True), \
                mock.patch.object(E2E, "android_adb", return_value="adb"), \
                mock.patch.object(E2E, "android_serial", return_value="emulator-5554"):
            planted = E2E.plant_legacy_fixture("just", folder, log, run=run)
        self.assertEqual(str(planted), folder + "/bir_data.db")
        fixture_calls = [c for c, _ in calls if c[:2] == ["just", "legacy-fixture"]]
        self.assertEqual(len(fixture_calls), 1)
        self.assertNotIn("/data/data", fixture_calls[0][2], "the host binary never sees the device path")
        adb_calls = [(c, i) for c, i in calls if c[0] == "adb"]
        self.assertTrue(adb_calls, "the fixture bytes must reach the device through adb")
        command, payload = adb_calls[-1]
        text = " ".join(map(str, command))
        self.assertIn("run-as", text)
        self.assertIn("base64", text)
        self.assertIn(folder + "/bir_data.db", text)
        import base64
        self.assertEqual(base64.b64decode((payload or "").encode()), b"fixture-bytes")

    def test_the_mock_room_store_on_android_is_pushed_to_the_device(self):
        """The room's device.db row reaches an emulator-side run folder through adb run-as, as a whole database."""
        import base64
        import sqlite3
        calls = []

        def run(command, input=None, **kwargs):
            calls.append((list(map(str, command)), input))
            return subprocess.CompletedProcess(command, 0, "", "")

        def refused(command, **kwargs):
            return subprocess.CompletedProcess(command, 1, "", "no space left")

        folder = f"/data/data/{E2E.ANDROID_HOST}/files/test-data/e2e-android-x"
        with mock.patch.object(E2E, "android_adb", return_value="adb"), \
                mock.patch.object(E2E, "android_serial", return_value="emulator-5554"), \
                mock.patch.dict(E2E.os.environ):
            E2E.os.environ.pop("ANDROID_SERIAL", None)
            E2E.seed_mock_room_store(folder, "practice-user-x", "someone@example.test", run=run)
            with self.assertRaisesRegex(E2E.SuiteError, "no space left"):
                E2E.seed_mock_room_store(folder, "practice-user-x", "someone@example.test", run=refused)
        self.assertEqual(len(calls), 1)
        command, payload = calls[0]
        self.assertEqual(command[:4], ["adb", "-s", "emulator-5554", "shell"])
        self.assertIn(f"run-as {E2E.ANDROID_HOST} ", command[4])
        self.assertIn(f"> {folder}/device.db", command[4])
        with tempfile.TemporaryDirectory() as host:
            store = Path(host) / "device.db"
            store.write_bytes(base64.b64decode(payload))
            connection = sqlite3.connect(store)
            try:
                rows = connection.execute("SELECT room_id, user_id, email FROM rooms").fetchall()
            finally:
                connection.close()
        self.assertEqual(rows, [(E2E.mock_room_id("practice-user-x"), "practice-user-x", "someone@example.test")])

    def test_planting_the_legacy_fixture_uses_only_the_run_database_path(self):
        self.assertTrue(E2E.just_has_recipe("e2e"))
        self.assertTrue(E2E.just_has_recipe("legacy-fixture"), "the merged checkout has the app-side seam")
        calls = []

        def run(command, **kwargs):
            calls.append(command)
            return subprocess.CompletedProcess(command, 0, "", "")

        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            device = folder / "device"
            device.mkdir()
            log = E2E.RunLog(None, echo=False)
            with mock.patch.object(E2E, "just_has_recipe", return_value=True):
                planted = E2E.plant_legacy_fixture("just", device, log, run=run)
            self.assertEqual(planted, device / "bir_data.db")
            self.assertEqual(calls, [["just", "legacy-fixture", str(device / "bir_data.db")]])
            calls.clear()
            planted = E2E.plant_legacy_fixture("just", device, log, "legacy-fixture-locked", run=run)
            self.assertEqual(planted, device / "bir_data.db")
            self.assertEqual(calls, [["just", "legacy-fixture-locked", str(device / "bir_data.db")]])
            calls.clear()
            with mock.patch.object(E2E, "just_has_recipe", return_value=True):
                E2E.plant_legacy_fixture("just", device, log, locked=True, run=run)
            self.assertEqual(calls, [["just", "legacy-fixture", str(device / "bir_data.db"), "locked"]])
            calls.clear()
            with mock.patch.object(E2E, "just_has_recipe", return_value=True):
                E2E.plant_legacy_fixture("just", device, log, locked_recovery=True, run=run)
            self.assertEqual(calls, [["just", "legacy-fixture", str(device / "bir_data.db"), "locked-recovery"]])
            with mock.patch.object(E2E, "just_has_recipe", return_value=False), \
                    self.assertRaises(E2E.SuiteError) as missing:
                E2E.plant_legacy_fixture("just", device, log, run=run)
            self.assertIn("legacy-fixture", str(missing.exception))

            def failing(command, **kwargs):
                return subprocess.CompletedProcess(command, 1, "", "no fixture")

            with mock.patch.object(E2E, "just_has_recipe", return_value=True), \
                    self.assertRaises(E2E.SuiteError) as failed:
                E2E.plant_legacy_fixture("just", folder, log, run=failing)
            self.assertIn("no fixture", str(failed.exception))

            def slow(command, **kwargs):
                raise subprocess.TimeoutExpired(command, kwargs.get("timeout"))

            with mock.patch.object(E2E, "just_has_recipe", return_value=True), \
                    self.assertRaises(E2E.SuiteError) as timed_out:
                E2E.plant_legacy_fixture("just", folder, log, run=slow)
            self.assertIn("120", str(timed_out.exception))

    def test_a_failing_plants_message_is_runlog_redacted(self):
        secret_path = "/private/plant-output"
        secret_tin = "12345678800000"

        def failing(command, **kwargs):
            return subprocess.CompletedProcess(command, 1, "", f"TIN {secret_tin} at {secret_path}/bir_data.db")

        with tempfile.TemporaryDirectory() as folder:
            log = E2E.RunLog(None, secrets_=[secret_path, secret_tin], echo=False)
            with mock.patch.object(E2E, "just_has_recipe", return_value=True), \
                    self.assertRaises(E2E.SuiteError) as failed:
                E2E.plant_legacy_fixture("just", Path(folder), log, run=failing)
        message = str(failed.exception)
        self.assertNotIn(secret_path, message)
        self.assertNotIn(secret_tin, message)
        self.assertIn("••••••••", message)

    def test_windows_commands_are_printed_with_windows_quoting(self):
        command = ["C:\\Android SDK\\platform-tools\\adb.exe", "-s", "emulator-5554", "shell", "run-as",
                   E2E.ANDROID_HOST, "rm", "-f", E2E.ANDROID_DEV_ENV]
        with mock.patch.object(E2E, "os", types.SimpleNamespace(name="nt")):
            self.assertEqual(E2E.command_for_user(["adb"] + command[1:]),
                             "adb -s emulator-5554 shell run-as "
                             "dev.goldcoders.bir rm -f files/nsh/dev.goldcoders.bir/dev.env")
            self.assertEqual(E2E.command_for_user(command),
                             "& 'C:\\Android SDK\\platform-tools\\adb.exe' -s emulator-5554 shell run-as "
                             "dev.goldcoders.bir rm -f files/nsh/dev.goldcoders.bir/dev.env")
        with mock.patch.object(E2E, "os", types.SimpleNamespace(name="posix")):
            self.assertEqual(E2E.command_for_user(command), E2E.shlex.join(command))


class RoomsMarkerProofTests(unittest.TestCase):
    def marker(self, folder, **changes):
        data = {"device_dir": str(Path(folder).resolve()), "rooms": True, "pid": 4321, "seam": 1}
        data.update(changes)
        return data

    def write_marker(self, folder, data):
        path = Path(folder) / ".ebirforms-test-device.json"
        if isinstance(data, str):
            path.write_text(data, encoding="utf-8")
        else:
            path.write_text(json.dumps(data), encoding="utf-8")
        return path

    def test_prepare_mock_device_dir_refuses_an_existing_folder_or_stale_marker(self):
        with tempfile.TemporaryDirectory() as folder:
            existing = Path(folder) / "run"
            existing.mkdir()
            self.write_marker(existing, self.marker(existing))
            with self.assertRaises(E2E.SuiteError) as raised:
                E2E.prepare_mock_device_dir(existing)
            self.assertIn("stale", str(raised.exception).lower())
            self.assertTrue((existing / ".ebirforms-test-device.json").exists())
            fresh = Path(folder) / "fresh"
            E2E.prepare_mock_device_dir(fresh)
            self.assertTrue(fresh.is_dir())

    def test_the_launch_marker_is_proved_when_it_appears_late_inside_the_bound(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder).resolve()
            proc = mock.Mock()
            proc.poll.return_value = None
            log = E2E.RunLog(None, echo=False)
            clock = [0.0]
            writes = []

            def sleep(seconds):
                clock[0] += seconds
                if len(writes) == 1:
                    self.write_marker(folder, self.marker(folder))
                writes.append(seconds)

            log_path = Path(folder) / "app.log"
            log_path.write_text("", encoding="utf-8")
            found = E2E.wait_for_device_marker(folder, proc, log_path, log, timeout_s=1, poll_s=0.25,
                                               sleep=sleep, now=lambda: clock[0])
            self.assertEqual(found["device_dir"], str(folder))
            self.assertTrue(any("device marker" in line for line in log.lines), log.lines)

    def test_a_partial_launch_marker_is_retried_until_complete(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder).resolve()
            self.write_marker(folder, "")
            proc = mock.Mock()
            proc.poll.return_value = None
            clock = [0.0]
            writes = []

            def sleep(seconds):
                clock[0] += seconds
                if not writes:
                    self.write_marker(folder, self.marker(folder))
                writes.append(seconds)

            found = E2E.wait_for_device_marker(folder, proc, folder / "app.log", E2E.RunLog(None, echo=False),
                                               timeout_s=1, poll_s=0.25, sleep=sleep, now=lambda: clock[0])
            self.assertEqual(found["device_dir"], str(folder))
            self.assertTrue(writes)

    def test_a_locked_launch_marker_is_retried_until_it_can_be_read(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder).resolve()
            marker = self.write_marker(folder, self.marker(folder))
            proc = mock.Mock()
            proc.poll.return_value = None
            real_read_text = Path.read_text
            locked = []

            def read_text(path, *args, **kwargs):
                if path == marker and len(locked) < 2:
                    locked.append(path)
                    raise PermissionError("being replaced")
                return real_read_text(path, *args, **kwargs)

            clock = [0.0]

            def sleep(seconds):
                clock[0] += seconds

            with mock.patch.object(Path, "read_text", read_text):
                found = E2E.wait_for_device_marker(folder, proc, folder / "app.log", E2E.RunLog(None, echo=False),
                                                   timeout_s=1, poll_s=0.25, sleep=sleep, now=lambda: clock[0])
            self.assertEqual(found["device_dir"], str(folder))
            self.assertEqual(len(locked), 2)

    def test_windows_extended_prefixes_are_normalised_before_comparison(self):
        for raw, plain in ((r"\\?\C:\Runs\one", r"C:\Runs\one"),
                           (r"\\?\UNC\server\share\one", r"\\server\share\one"),
                           (r"C:\Runs\one", r"C:\Runs\one")):
            with self.subTest(raw=raw):
                self.assertEqual(E2E.mock_layout_path(PureWindowsPath(raw)), PureWindowsPath(plain))
        folder = PureWindowsPath(r"C:\Runs\one")
        marker = {"device_dir": r"\\?\C:\Runs\one", "rooms": True, "pid": 4321, "seam": 1}
        self.assertIsNone(E2E.device_marker_problem(marker, folder))

    def test_a_missing_launch_marker_is_the_exact_pre_seam_refusal(self):
        with tempfile.TemporaryDirectory() as folder:
            proc = mock.Mock()
            proc.poll.return_value = None
            clock = [0.0]

            def sleep(seconds):
                clock[0] += seconds

            log_path = Path(folder) / "app.log"
            log_path.write_text("", encoding="utf-8")
            with self.assertRaises(E2E.SuiteError) as raised:
                E2E.wait_for_device_marker(Path(folder), proc, log_path, E2E.RunLog(None, echo=False),
                                           timeout_s=0.5, poll_s=0.25, sleep=sleep, now=lambda: clock[0])
            self.assertEqual(str(raised.exception),
                             "this app build has no BIR_DEVICE_DIR seam: mock sign-in runs need an app with it "
                             "(see docs/proof/E2E.md)")

    def test_bad_launch_markers_are_refused(self):
        with tempfile.TemporaryDirectory() as root:
            root = Path(root).resolve()
            folder = root / "run"
            folder.mkdir()
            cases = (
                ("wrong folder", self.marker(folder, device_dir=str(root)), "not the per-run folder"),
                ("rooms false", self.marker(folder, rooms=False), "rooms"),
                ("seam missing", {k: v for k, v in self.marker(folder).items() if k != "seam"}, "seam"),
                ("unparsable", "not json", "JSON"),
                ("bad pid", self.marker(folder, pid=0), "pid"),
            )
            for name, data, expected in cases:
                with self.subTest(name=name):
                    marker = self.write_marker(folder, data)
                    proc = mock.Mock()
                    proc.poll.return_value = None
                    clock = [0.0]

                    def sleep(seconds):
                        clock[0] += seconds

                    with self.assertRaises(E2E.SuiteError) as raised:
                        E2E.wait_for_device_marker(folder, proc, folder / "app.log", E2E.RunLog(None, echo=False),
                                                   timeout_s=1, poll_s=0.1, sleep=sleep,
                                                   now=lambda: clock[0])
                    self.assertIn(expected, str(raised.exception))
                    marker.unlink()

    def test_an_early_launcher_exit_reports_the_apps_own_error_line(self):
        with tempfile.TemporaryDirectory() as folder:
            log_path = Path(folder) / "app.log"
            log_path.write_text("build noise\ninvalid BIR_DEVICE_DIR: relative path\n", encoding="utf-8")
            proc = mock.Mock()
            proc.poll.return_value = 2
            proc.returncode = 2
            with self.assertRaises(E2E.SuiteError) as raised:
                E2E.wait_for_device_marker(Path(folder), proc, log_path, E2E.RunLog(None, echo=False),
                                           timeout_s=30, poll_s=0.1, sleep=lambda seconds: None,
                                           now=lambda: 0.0)
            self.assertIn("invalid BIR_DEVICE_DIR: relative path", str(raised.exception))
            self.assertNotIn("no BIR_DEVICE_DIR seam", str(raised.exception))

    def test_the_post_sign_in_database_proof_retries_until_the_room_is_open(self):
        folder = Path(tempfile.gettempdir()).resolve() / "e2e-proof-room"
        room = folder / "rooms" / "room"
        room.mkdir(parents=True, exist_ok=True)
        self.addCleanup(shutil.rmtree, folder, True)
        (room / "bir_data.db").write_text("db", encoding="utf-8")
        answers = [
            {"device_dir": str(folder), "rooms_mode": True},
            {"device_dir": str(folder), "rooms_mode": True,
             "database_path": str(folder / "rooms" / "room" / "bir_data.db")},
        ]

        class Data:
            def __init__(self):
                self.calls = 0

            def json(self, *args, **kwargs):
                answer = answers[min(self.calls, len(answers) - 1)]
                self.calls += 1
                return 0, {"result": answer}, ""

        data = Data()
        context = {"device_dir": folder, "target": "macos"}
        clock = [0.0]

        def sleep(seconds):
            clock[0] += seconds

        self.assertTrue(E2E.mock_layout_is_proven(data, context, E2E.RunLog(None, echo=False), need_database=True,
                                                  timeout_s=1, poll_s=0.25, sleep=sleep,
                                                  now=lambda: clock[0]))
        self.assertEqual(data.calls, 2)
        self.assertEqual(context["database_path"], str(folder / "rooms" / "room" / "bir_data.db"))


class SignInBoundaryParserTests(unittest.TestCase):
    def problems_for(self, folder, line):
        name = "case.wants"
        write(folder, name, line + "\n")
        suite = suite_of(folder, [{"name": "sign-in", "file": name, "sign_in": True}])
        return "\n".join(E2E.check_suite(suite, extra_params=E2E.mock_account_params(), accounts="mock"))

    def test_parser_ambiguity_probes_are_refused(self):
        probes = (
            "assert --name --screenshot gate-root home",
            r"assert gate-root\ --id home",
            "assert gate-root --id home",
        )
        with tempfile.TemporaryDirectory() as folder:
            for line in probes:
                with self.subTest(line=line):
                    self.assertIn("sign_in recipes may use only", self.problems_for(folder, line))

    def test_a_control_character_cannot_split_a_sign_in_step_differently(self):
        with tempfile.TemporaryDirectory() as folder:
            for control in ("\x1c", "\x1d", "\x1e", "\x85"):
                line = f"assert gate-root --name x{control}#y --id home"
                with self.subTest(control=repr(control)):
                    problems = self.problems_for(folder, line)
                    self.assertIn("control character", problems)
                    steps = E2E.recipe_steps(Path(folder) / "case.wants")
                    self.assertEqual(steps[0].get("target"), "home")
            self.assertEqual("", self.problems_for(folder, "click\tgate-continue"))

    def test_json_sign_in_steps_refuse_control_characters_except_tab(self):
        step = {"op": "assert", "target": "gate-root\x1c"}
        self.assertEqual(E2E.sign_in_recipe_problem(step), "a control character")
        step = {"op": "type", "target": "gate-email", "text": "a@example.com\x85"}
        self.assertEqual(E2E.sign_in_recipe_problem(step), "a control character")
        step = {"op": "type", "target": "gate-email", "text": "a@example.com\t"}
        self.assertIsNone(E2E.sign_in_recipe_problem(step))

    def test_setup_containers_are_observation_only_and_pointer_modifiers_are_refused(self):
        containers = ("setup-root", "setup-card", "setup-pin-card", "setup-key-card", "setup-taxpayer")
        with tempfile.TemporaryDirectory() as folder:
            for target in containers:
                with self.subTest(target=target):
                    self.assertIn("sign_in recipes may use only", self.problems_for(folder, f"click {target}"))
                    self.assertIn("sign_in recipes may use only", self.problems_for(folder, f"scroll {target}"))
                    self.assertEqual("", self.problems_for(folder, f"assert {target}"))
                    self.assertEqual("", self.problems_for(folder,
                                                           f"wait_until --timeout-ms 100 {target}"))
            for line in ("press setup-helpdesk --within 1,2", "click --delivery virtual setup-helpdesk"):
                with self.subTest(line=line):
                    self.assertIn("sign_in recipes may use only", self.problems_for(folder, line))

    def test_json_sign_in_steps_refuse_within_and_delivery_fields(self):
        for step in ({"op": "press", "target": "setup-helpdesk", "within": "1,2"},
                     {"op": "click", "target": "setup-helpdesk", "delivery": "virtual"}):
            with self.subTest(step=step):
                self.assertIn("sign_in recipes may use only",
                              "\n".join(E2E.step_problems([step], {}, "x.json", {"sign_in": True})))

    def test_sign_in_steps_refuse_step_level_flags_on_acting_ops(self):
        with tempfile.TemporaryDirectory() as folder:
            for line in ("click --screenshot setup-helpdesk", "click --fp 9 setup-helpdesk",
                         "type --key-delay-ms 20 setup-helpdesk secret"):
                with self.subTest(line=line):
                    self.assertIn("sign_in recipes may use only", self.problems_for(folder, line))
        for field, step in (
            ("screenshot", {"op": "click", "target": "setup-helpdesk", "screenshot": True}),
            ("key_delay_ms", {"op": "type", "target": "setup-helpdesk", "text": "x", "key_delay_ms": 20}),
            ("expect_fingerprint", {"op": "click", "target": "setup-helpdesk", "expect_fingerprint": 9}),
        ):
            with self.subTest(field=field):
                self.assertIn("sign_in recipes may use only",
                              "\n".join(E2E.step_problems([step], {}, "x.json", {"sign_in": True})))

    def test_json_sign_in_assertions_refuse_unmodeled_assertion_fields(self):
        self.assertEqual(E2E.sign_in_recipe_problem({"op": "assert", "target": "gate-root", "screenshot": True},
                                                    secret_started=True), "flag 'screenshot'")
        self.assertIsNone(E2E.sign_in_recipe_problem({"op": "assert", "target": "frame", "exists": False}))
        self.assertEqual(E2E.sign_in_recipe_problem({"op": "assert", "target": "frame", "exists": True}), "flag 'exists'")
        self.assertEqual(E2E.sign_in_recipe_problem({"op": "assert", "target": "sign-in", "exists": False}), "flag 'exists'")
        for field in ("value", "role", "checked", "exists", "visible", "in_viewport", "absent", "state",
                      "states", "fp", "key_delay_ms"):
            step = {"op": "assert", "target": "gate-root", field: True}
            with self.subTest(field=field):
                self.assertIn("sign_in recipes may use only",
                              "\n".join(E2E.step_problems([step], {}, "x.json", {"sign_in": True})))

    def test_an_explicit_screenshot_result_is_copied_into_the_recipe_evidence(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "scratch" / "print-preview.png"
            source.parent.mkdir()
            source.write_bytes(b"\x89PNG\r\n\x1a\n" + b"png")
            evidence = root / "evidence"
            evidence.mkdir()
            receipt_path = evidence / "receipt.json"
            receipt = {"steps": [{"id": "shot-print", "result": {"path": str(source)}}]}
            out = E2E.materialize_explicit_screenshots(receipt, receipt_path, evidence)
            copied = evidence / "shot-print-explicit.png"
            self.assertEqual(out["steps"][0]["result"]["path"], str(copied))
            self.assertEqual(copied.read_bytes(), source.read_bytes())

    def test_sign_in_viewport_is_an_observation_only_step(self):
        steps = [{"op": "viewport", "width": 1440, "height": 900},
                 {"op": "wait_until", "target": "gate-root", "screenshot": True}]
        self.assertEqual(E2E.step_problems(steps, E2E.mock_account_params(), "x.json", {"sign_in": True}, accounts="mock"), [])

    def test_sign_in_observation_screenshots_are_allowed_only_before_secret_entry(self):
        before = [{"op": "wait_until", "target": "gate-root", "screenshot": True},
                  {"op": "type", "target": "gate-code-boxes", "text": "$code_1"}]
        self.assertEqual(E2E.step_problems(before, E2E.mock_account_params(), "x.json", {"sign_in": True}, accounts="mock"), [])
        after = [{"op": "type", "target": "gate-code-boxes", "text": "$code_1"},
                 {"op": "wait_until", "target": "gate-root", "screenshot": True}]
        problems = E2E.step_problems(after, E2E.mock_account_params(), "x.json", {"sign_in": True}, accounts="mock")
        self.assertIn("flag 'screenshot'", "\n".join(problems))
        pin_after = [{"op": "type", "target": "set-pin-first", "text": "$owner_pin"},
                     {"op": "assert", "target": "set-pin-page", "screenshot": True}]
        problems = E2E.step_problems(pin_after, E2E.mock_account_params(), "x.json", {"sign_in": True}, accounts="mock")
        self.assertIn("flag 'screenshot'", "\n".join(problems))

    def test_the_setup_ids_are_exactly_the_ids_in_the_tsx(self):
        text = (E2E.ROOT / "nsh" / "screens" / "auth" / "Setup.tsx").read_text(encoding="utf-8")
        found = set(re.findall(r'testID="([^"]+)"', text))
        self.assertEqual(found, {"setup-root", "setup-card", "setup-solo", "setup-helpdesk", "setup-pin-card",
                                 "setup-admin-pin", "setup-back", "setup-pin-submit", "setup-key-card",
                                 "setup-key", "setup-key-done", "setup-taxpayer"})
        self.assertNotIn("setup-solo-card", found)
        self.assertNotIn("setup-helpdesk-card", found)


class ProcessControlTests(unittest.TestCase):
    def test_the_e2e_docs_name_the_cancellation_boundary_and_fresh_queue_database(self):
        text = (E2E.ROOT / "docs" / "proof" / "E2E.md").read_text(encoding="utf-8")
        self.assertIn("SIGTERM and SIGHUP", text)
        self.assertIn("Verification boundary", text)
        self.assertIn("`queue` and `queue-send` recipes need a fresh database", text)
        self.assertNotIn("taskkill /F /IM mock_account.exe", text)
        self.assertIn("taskkill /PID <pid> /T /F", text)
        self.assertIn("adb -s <serial> shell run-as dev.goldcoders.bir rm -f "
                      "files/nsh/dev.goldcoders.bir/dev.env", text)
        self.assertIn("adb -s <serial> reverse --remove tcp:3008", text)

    def test_agent_instructions_name_the_mock_bypass_exception(self):
        sentence = ("One exception: the runner's mock-account mode may leave the sign-in bypass off only because "
                    "it pins sign-in to a loopback mock account server; the other safety settings are unchanged.")
        for file in ("AGENTS.md", "nsh/AGENTS.md"):
            with self.subTest(file=file):
                self.assertIn(sentence, (E2E.ROOT / file).read_text(encoding="utf-8"))

    @unittest.skipUnless(os.name == "posix", "SIGHUP is POSIX-only")
    def test_sigterm_and_sighup_are_converted_to_keyboard_interrupts(self):
        before = {name: E2E.signal.getsignal(getattr(E2E.signal, name)) for name in ("SIGTERM", "SIGHUP")}
        with E2E.termination_as_keyboard_interrupt():
            for name in ("SIGTERM", "SIGHUP"):
                handler = E2E.signal.getsignal(getattr(E2E.signal, name))
                self.assertTrue(callable(handler), name)
                self.assertNotEqual(handler, before[name], name)
        for name, handler in before.items():
            self.assertEqual(E2E.signal.getsignal(getattr(E2E.signal, name)), handler)

    @unittest.skipUnless(os.name == "posix", "os.killpg does not exist on Windows")
    def test_posix_stop_kills_a_process_group_that_survives_the_launcher(self):
        proc = mock.Mock()
        proc.poll.return_value = None
        proc.pid = 4321
        proc.wait.return_value = 0
        log = E2E.RunLog(None, echo=False)
        with mock.patch.object(E2E.os, "killpg") as killpg:
            E2E.stop(proc, log)
        self.assertEqual([call.args for call in killpg.call_args_list], [
            (4321, E2E.signal.SIGINT), (4321, 0), (4321, E2E.signal.SIGKILL)])

    def test_windows_stop_uses_taskkill_for_the_whole_process_tree(self):
        proc = mock.Mock()
        proc.poll.return_value = None
        proc.pid = 4321
        proc.wait.side_effect = [subprocess.TimeoutExpired("cmd", 30), None]
        runs = []

        def run(command, **kwargs):
            runs.append(command)
            return subprocess.CompletedProcess(command, 0, "", "")

        log = E2E.RunLog(None, echo=False)
        with mock.patch.object(E2E.os, "name", "nt"), \
                mock.patch.object(E2E.subprocess, "run", side_effect=run):
            E2E.stop(proc, log)
        self.assertEqual(runs[0][:2], ["taskkill", "/PID"])
        self.assertIn("4321", runs[0])
        self.assertIn("/T", runs[0])
        self.assertIn("/F", runs[0])

    def test_windows_stop_uses_taskkill_after_a_graceful_ctrl_break(self):
        proc = mock.Mock()
        proc.poll.return_value = None
        proc.pid = 4321
        proc.wait.return_value = 0
        runs = []
        log = E2E.RunLog(None, echo=False)
        with mock.patch.object(E2E.os, "name", "nt"), \
                mock.patch.object(E2E.subprocess, "run", side_effect=lambda command, **kwargs: runs.append(command)):
            E2E.stop(proc, log)
        proc.send_signal.assert_called_once_with(getattr(E2E.signal, "CTRL_BREAK_EVENT", E2E.signal.SIGTERM))
        self.assertEqual(len(runs), 1)
        self.assertEqual(runs[0][:2], ["taskkill", "/PID"])
        self.assertIn("4321", runs[0])

    def test_windows_stop_uses_taskkill_even_when_the_launcher_already_exited(self):
        proc = mock.Mock()
        proc.poll.return_value = 0
        proc.pid = 4321
        runs = []
        log = E2E.RunLog(None, echo=False)
        with mock.patch.object(E2E.os, "name", "nt"), \
                mock.patch.object(E2E.subprocess, "run", side_effect=lambda command, **kwargs: runs.append(command)):
            E2E.stop(proc, log)
        self.assertEqual(len(runs), 1)
        self.assertEqual(runs[0][:2], ["taskkill", "/PID"])
        self.assertIn("4321", runs[0])

    @unittest.skipUnless(os.name == "nt", "the Windows twin of the POSIX process-group test")
    def test_windows_stop_by_pid_on_every_exit_path(self):
        proc = mock.Mock()
        proc.poll.return_value = None
        proc.pid = 4321
        proc.wait.return_value = 0
        with mock.patch.object(E2E.subprocess, "run") as run:
            E2E.stop(proc, E2E.RunLog(None, echo=False))
        run.assert_called_once()
        self.assertEqual(run.call_args.args[0][:2], ["taskkill", "/PID"])


class FileTests(unittest.TestCase):
    def test_files_other_programs_wrote_are_masked_and_the_scratch_database_removed(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            log = E2E.RunLog(None, secrets_=["s3cret"], echo=False)
            receipt = write(folder, "receipt.json", '{"error": "token s3cret refused"}')
            E2E.redact_file(receipt, log)
            self.assertNotIn("s3cret", receipt.read_text())
            db = folder / "e2e.db"
            state_files = [Path(f"{db}.buwiz-cloud-account.json"), Path(f"{db}.buwiz-pending-sign-in.json"),
                           folder / "buwiz-cloud-account.json", folder / "buwiz-pending-sign-in.json"]
            for path in (db, Path(f"{db}-wal"), Path(f"{db}-shm"), *state_files):
                path.write_text("x")
            E2E.remove_scratch(db, log)
            self.assertEqual(sorted(p.name for p in folder.iterdir()), [
                "buwiz-cloud-account.json", "buwiz-pending-sign-in.json", "e2e.db.buwiz-cloud-account.json",
                "e2e.db.buwiz-pending-sign-in.json", "receipt.json"])

    def test_files_other_programs_wrote_carry_no_machine_home(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            home = folder / "machine-home"
            evidence = home / "evidence"
            evidence.mkdir(parents=True)
            receipt = write(folder, "receipt.json", json.dumps({"screenshot": {"path": str(evidence / "shot.png")}}))
            with mock.patch.object(E2E.Path, "home", return_value=home):
                E2E.redact_file(receipt, E2E.RunLog(None, echo=False))
                suffix = os.sep + "evidence" + os.sep + "shot.png"
                self.assertEqual(E2E.portable_home_text(str(evidence / "shot.png")),
                                 ("%USERPROFILE%" if os.name == "nt" else "$HOME") + suffix)
            self.assertNotIn(str(home), receipt.read_text(encoding="utf-8"))
            self.assertIn(("USERPROFILE" if os.name == "nt" else "HOME"), receipt.read_text(encoding="utf-8"))

    def test_report_json_carries_no_machine_home_and_report_md_keeps_relative_links(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            home = folder / "machine-home"
            out = home / "evidence" / "run"
            shot = out / "01-a" / "failure.png"
            shot.parent.mkdir(parents=True)
            shot.write_bytes(b"png")
            header = {"suite": "smoke", "target": "macos", "features": ["press"], "out": str(out)}
            results = [{"name": "a", "status": "fail", "ms": 1, "error": f"see {out}", "screenshot": str(shot)}]
            with mock.patch.object(E2E.Path, "home", return_value=home):
                E2E.write_report(out, header, results)
            replacement = "%USERPROFILE%" if os.name == "nt" else "$HOME"
            report = json.loads((out / "report.json").read_text(encoding="utf-8"))
            self.assertEqual(report["out"], replacement + os.sep + "evidence" + os.sep + "run")
            self.assertEqual(report["recipes"][0]["screenshot"],
                             replacement + os.sep + "evidence" + os.sep + "run" + os.sep + "01-a" + os.sep + "failure.png")
            self.assertIn("[screenshot](01-a/failure.png)", (out / "report.md").read_text(encoding="utf-8"))
            self.assertNotIn(str(home), (out / "report.md").read_text(encoding="utf-8"))

    def test_the_mock_scratch_folder_takes_the_device_store_with_it(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder) / "agents" / "e2e-macos-20261128-010203-u"
            room = root / "rooms" / "room"
            room.mkdir(parents=True)
            for path in (root / "bir_data.db", root / "device.db", root / "buwiz-install-id",
                         root / "buwiz_submit_device_key.txt", root / "bir_data.db.buwiz-cloud-account.json",
                         root / "bir_data.db.buwiz-pending-sign-in.json", room / "bir_data.db"):
                path.write_text("x")
            log = E2E.RunLog(None, echo=False)
            self.assertTrue(E2E.remove_mock_scratch(root, log))
            self.assertFalse(root.exists())
            self.assertTrue(any("mock device store and scratch database removed" in line for line in log.lines),
                            log.lines)

    def test_the_mock_sign_in_pin_shadows_stale_defaults_and_cleanup_removes_only_the_pin(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            db = folder / "e2e.db"
            defaults = (folder / "buwiz-cloud-account.json", folder / "buwiz-pending-sign-in.json")
            for path in defaults:
                path.write_text("stale shared sign-in")
            env = {}
            pinned = E2E.pin_account_state(env, db)
            self.assertNotEqual(pinned, defaults)
            self.assertEqual(env["BUWIZ_CLOUD_ACCOUNT_FILE"], str(pinned[0]))
            self.assertEqual(env["BUWIZ_PENDING_SIGN_IN_FILE"], str(pinned[1]))
            for path in pinned:
                path.write_text("this run's sign-in")
            E2E.remove_files(pinned, E2E.RunLog(None, echo=False))
            self.assertEqual([path.read_text() for path in defaults], ["stale shared sign-in"] * 2)
            self.assertFalse(any(path.exists() for path in pinned))

    def test_on_windows_a_scratch_database_still_held_is_retried_elsewhere_reported_at_once(self):
        real_unlink = Path.unlink
        for system, removed, tries in (("nt", True, 3), ("posix", False, 1)):
            with tempfile.TemporaryDirectory() as folder:
                db = Path(folder) / "e2e.db"
                db.write_text("x")
                calls = []

                def unlink(path, *args, **kwargs):
                    if path.name == "e2e.db":
                        calls.append(path)
                        if len(calls) < 3:
                            raise PermissionError("used by another process")
                    return real_unlink(path, *args, **kwargs)

                log = E2E.RunLog(None, echo=False)
                with mock.patch.object(Path, "unlink", unlink), mock.patch.object(E2E.time, "sleep"), \
                        mock.patch.object(E2E, "os", mock.Mock(name=system)) as fake_os:
                    fake_os.name = system
                    E2E.remove_scratch(db, log)
                self.assertEqual((db.exists(), len(calls)), (not removed, tries), system)
                self.assertEqual(any("scratch database removed" in line for line in log.lines), removed, system)
                self.assertEqual(any("not removed" in line for line in log.lines), not removed, system)

    def test_env_guard_problems_name_missing_or_restored_keys_without_values(self):
        info = {"ok": True, "result": {"env_guard": {
            "skip": ["BIR_AUTH_BYPASS", "BIR_SFTP_LIVE", "BIR_SFTP_HOST"],
            "present": ["BIR_SFTP_HOST"],
        }}}
        self.assertEqual(E2E.env_guard_problems(info, ("BIR_AUTH_BYPASS", "BIR_SFTP_LIVE")), [])
        problems = E2E.env_guard_problems(info, ("BIR_AUTH_BYPASS", "BIR_SFTP_HOST", "BIR_SFTP_PASSWORD"))
        self.assertIn("BIR_SFTP_HOST is present in the launched process", problems)
        self.assertIn("BIR_SFTP_PASSWORD is not in the app's dotenv skip list", problems)
        self.assertEqual(E2E.env_guard_problems({"result": {}}, ("BIR_AUTH_BYPASS",)),
                         ["app.env_guard has no env_guard report"])

    def test_app_database_reads_app_info(self):
        class Data:
            def json(self, *args, timeout=0):
                return 0, {"ok": True, "result": {"app": "bir-shell", "database": "test"}}, ""

        class Silent:
            def json(self, *args, timeout=0):
                return 1, None, "approval required: the app is locked"

        log = E2E.RunLog(None, echo=False)
        self.assertEqual(E2E.app_database(Data(), log), "test")
        self.assertIsNone(E2E.app_database(Silent(), log))

    def test_a_refused_hello_is_not_ready_but_an_admitted_env_guard_probe_is(self):
        class LockedData:
            def hello(self):
                return {"ok": False, "error": "The app is locked."}

            def json(self, *args, timeout=0):
                if args[:2] == ("invoke", "app.env_guard"):
                    return 0, {"ok": True, "result": {"env_guard": {
                        "skip": ["BIR_AUTH_BYPASS"], "present": ["BIR_AUTH_BYPASS"]}}}, ""
                return 1, {"ok": False, "error": "The app is locked."}, "The app is locked."

        log = E2E.RunLog(None, echo=False)
        with mock.patch.object(E2E.time, "sleep"):
            self.assertIsNone(E2E.wait_for(LockedData(), None, 0.01, log, "data plane"))
            ready = E2E.wait_for(LockedData(), None, 1, log, "data plane",
                                 probe=lambda agent: E2E.env_guard_probe(agent)[0])
        self.assertIsInstance(ready, dict)
        problems = E2E.env_guard_problems(ready, ("BIR_AUTH_BYPASS",))
        self.assertIn("BIR_AUTH_BYPASS is present in the launched process", problems)

    def test_the_mock_relay_guard_keeps_only_the_runner_started_loopback_url(self):
        text = (E2E.ROOT / "justfile").read_text(encoding="utf-8")
        unix_at = text.index("[unix]\nnsh-run-agent")
        windows_at = text.index("[windows]\nnsh-run-agent")
        unix = text[unix_at:windows_at]
        windows = text[windows_at:]
        self.assertIn('if [ -n "${E2E_MOCK_RELAY:-}" ]; then', unix)
        self.assertIn('if [ "$E2E_MOCK_RELAY" != "${BIR_RELAY_URL:-}" ]; then', unix)
        self.assertIn('== *@* ]] || [[ ! "${BIR_RELAY_URL:-}" =~ ^http://(127\\.0\\.0\\.1|localhost|\\[::1\\]):[0-9]+(/|$)', unix)
        self.assertIn('keep="$keep BIR_RELAY_URL"', unix)
        self.assertIn('if ($env:E2E_MOCK_RELAY)', windows)
        self.assertIn("$env:BIR_RELAY_URL.Contains('@')", windows)
        self.assertIn('if ($env:E2E_MOCK_RELAY -cne $env:BIR_RELAY_URL)', windows)
        self.assertIn('$guardKeep = "$guardKeep BIR_RELAY_URL"', windows)
        userinfo = "http://127.0.0.1:80@some-other-host/"
        strict = re.compile(r"^http://(localhost|127\.0\.0\.1|\[::1\]):[0-9]+(/|$)")
        self.assertFalse(bool(strict.match(userinfo)) and "@" not in userinfo)
        self.assertFalse(E2E.is_loopback_url(userinfo))
        self.assertTrue(E2E.is_loopback_url("http://127.0.0.1:51234"))

    def test_a_non_loopback_relay_url_is_still_stripped_without_the_runner_marker(self):
        bash = script_bash()
        if bash is None:
            self.skipTest("no bash on this machine")
        script = (
            "BIR_RELAY_URL=https://relay.example; "
            "source scripts/dotenv-skip-guard.sh; "
            "if [ -n \"${BIR_RELAY_URL+x}\" ]; then echo present; else echo absent; fi"
        )
        ran = subprocess.run([bash, "-c", script], cwd=E2E.ROOT, env={"PATH": os.environ.get("PATH", "")},
                             capture_output=True, text=True, timeout=10)
        self.assertEqual((ran.returncode, ran.stdout.strip()), (0, "absent"), ran.stderr)

    def test_runner_steps_need_their_allowance_and_mock_accounts(self):
        with tempfile.TemporaryDirectory() as folder:
            suite = suite_of(folder, [{"name": "server-ends", "runner": "end-mock-session"}])
            problems = "\n".join(E2E.check_suite(suite, accounts="mock"))
            self.assertIn("not in the suite", problems)
            suite["runner_steps"] = ["end-mock-session"]
            problems = "\n".join(E2E.check_suite(suite, accounts="bypass"))
            self.assertIn("needs --accounts mock", problems)
            self.assertEqual(E2E.check_suite(suite, accounts="mock"), [])
            suite["recipes"][0]["runner"] = "invented"
            problems = "\n".join(E2E.check_suite(suite, accounts="mock"))
            self.assertIn("unknown runner step", problems)

    def test_foreground_wait_is_only_tin_read_on_a_mock_recipe_entry(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "one.json", json.dumps({"v": 1, "steps": [{"id": "x", "op": "click", "target": "x"}]}))
            entry = {"name": "return", "file": "one.json", "accounts": "mock", "foreground_wait": "tin-read"}
            suite = suite_of(folder, [entry])
            self.assertEqual(E2E.check_suite(suite, accounts="mock"), [])
            suite["recipes"][0]["foreground_wait"] = "settle"
            problems = "\n".join(E2E.check_suite(suite, accounts="mock"))
            self.assertIn('foreground_wait may only be "tin-read"', problems)
            suite["recipes"][0]["foreground_wait"] = "tin-read"
            suite["recipes"][0]["accounts"] = "bypass"
            problems = "\n".join(E2E.check_suite(suite, accounts="bypass"))
            self.assertIn('foreground_wait "tin-read" needs a mock recipe entry', problems)

    def test_the_relay_positive_control_step_needs_the_relay_and_counts_inbox_files(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            suite = suite_of(folder, [{"name": "positive", "runner": "await-mock-relay-submission"}])
            suite["runner_steps"] = ["await-mock-relay-submission"]
            problems = "\n".join(E2E.check_suite(suite, accounts="mock"))
            self.assertIn("needs the suite's mock relay", problems)
            suite["runner_mock_relay"] = True
            self.assertEqual(E2E.check_suite(suite, accounts="mock"), [])
            root = folder / "mock-relay"
            (root / "inbox" / "2551Qv2018").mkdir(parents=True)
            (root / "inbox" / "2551Qv2018" / "one.xml").write_text("x", encoding="utf-8")
            context = {"mock_relay_root": root}
            error = E2E.await_mock_relay_submission_now({"count": 1, "timeout_ms": 100}, context, E2E.RunLog(None, echo=False))
            self.assertIsNone(error)
            error = E2E.await_mock_relay_submission_now({"count": 2, "timeout_ms": 1}, context, E2E.RunLog(None, echo=False))
            self.assertIn("fewer than the positive control's 2", error)

    def test_the_pin_reset_mail_step_reads_the_mock_log(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            log_path = folder / "mock-account.log"
            context = {"out": folder}
            error = E2E.assert_mock_pin_reset_mails_now(context, E2E.RunLog(None, echo=False))
            self.assertIn("cannot be read", error)
            log_path.write_text("[mock-account] PIN reset mail for account-a@example.com: Your eBIRForms PIN reset code\n", encoding="utf-8")
            error = E2E.assert_mock_pin_reset_mails_now(context, E2E.RunLog(None, echo=False))
            self.assertIn("did not record both", error)
            with log_path.open("a", encoding="utf-8") as out:
                out.write("[mock-account] PIN reset mail for account-a@example.com: A PIN reset was asked for in eBIRForms\n")
            self.assertIsNone(E2E.assert_mock_pin_reset_mails_now(context, E2E.RunLog(None, echo=False)))

    def test_the_relay_count_assertion_holds_only_at_the_count_the_end_captured(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            suite = suite_of(folder, [{"name": "nothing-sent", "runner": "assert-mock-relay-count"}])
            suite["runner_steps"] = ["assert-mock-relay-count"]
            problems = "\n".join(E2E.check_suite(suite, accounts="mock"))
            self.assertIn("needs the suite's mock relay", problems)
            suite["runner_mock_relay"] = True
            self.assertEqual(E2E.check_suite(suite, accounts="mock"), [])
            problems = "\n".join(E2E.check_suite(suite, accounts="bypass"))
            self.assertIn("needs --accounts mock", problems)
            root = folder / "mock-relay"
            (root / "inbox").mkdir(parents=True)
            context = {"mock_relay_root": root, "mock_relay_count_at_end": 0}
            error = E2E.assert_mock_relay_count_now({}, context, E2E.RunLog(None, echo=False))
            self.assertIsNone(error, "an unmoved empty inbox holds")
            (root / "inbox" / "escaped.xml").write_text("x", encoding="utf-8")
            error = E2E.assert_mock_relay_count_now({}, context, E2E.RunLog(None, echo=False))
            self.assertIn("a send escaped after the end", error)
            error = E2E.assert_mock_relay_count_now({"count": 1}, context, E2E.RunLog(None, echo=False))
            self.assertIsNone(error, "an explicit count names what the end left when the entry carries one")

    def test_starting_the_mock_relay_can_hold_its_first_answers_unavailable(self):
        class Alive:
            pid = 4321
            returncode = None

            def poll(self):
                return None

        fake = Alive()
        calls = []
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)

            def popen(command, **kwargs):
                calls.append(command)
                return fake

            def sleep(seconds):
                (folder / "mock-relay.log").write_text(
                    "[mock-relay] listening on http://127.0.0.1:51234\n", encoding="utf-8")

            proc, url, root = E2E.start_mock_relay("just", {}, folder, E2E.RunLog(None, echo=False), 5,
                                                   popen=popen, sleep=sleep, port=51234, failure="unavailable")
        self.assertIs(proc, fake)
        self.assertEqual((url, root), ("http://127.0.0.1:51234", folder / "mock-relay"))
        self.assertEqual(calls[0][-2:], ["--fail", "unavailable"])
        self.assertIn("--port", calls[0])
        self.assertIn("51234", calls[0])

    def test_a_restarted_mock_relay_reads_only_its_own_listening_line(self):
        class Alive:
            def poll(self):
                return None

        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            log = folder / "mock-relay.log"
            log.write_text("[mock-relay] listening on http://127.0.0.1:51234\n", encoding="utf-8")
            seen = []

            def popen(command, **kwargs):
                return Alive()

            def sleep(seconds):
                seen.append(E2E.mock_relay_listening_url(log, log.stat().st_size))
                raise RuntimeError("stop the proof loop")

            with mock.patch.object(E2E, "stop"):
                with self.assertRaisesRegex(RuntimeError, "stop the proof loop"):
                    E2E.start_mock_relay("just", {}, folder, E2E.RunLog(None, echo=False), 5,
                                     popen=popen, sleep=sleep, port=51234)
        self.assertEqual(seen, [None])

    def test_suite_runner_mock_relay_is_a_boolean_loopback_mode(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "one.wants", "wait_until one --timeout-ms 1\n")
            suite = suite_of(folder, [{"name": "one", "file": "one.wants"}])
            suite["runner_mock_relay"] = "yes"
            problems = "\n".join(E2E.check_suite(suite, accounts="mock"))
            self.assertIn('suite "runner_mock_relay" is true or false', problems)
            suite["runner_mock_relay"] = True
            self.assertEqual(E2E.check_suite(suite, accounts="mock"), [])

    def test_starting_the_mock_relay_waits_for_its_loopback_url(self):
        class Alive:
            pid = 4321
            returncode = None

            def poll(self):
                return None

        fake = Alive()
        calls = []
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)

            def popen(command, **kwargs):
                calls.append(command)
                return fake

            def sleep(seconds):
                (folder / "mock-relay.log").write_text(
                    "[mock-relay] listening on http://127.0.0.1:51234\n", encoding="utf-8")

            proc, url, root = E2E.start_mock_relay("just", {}, folder, E2E.RunLog(None, echo=False), 5,
                                                   popen=popen, sleep=sleep)
        self.assertIs(proc, fake)
        self.assertEqual((url, root), ("http://127.0.0.1:51234", folder / "mock-relay"))
        self.assertEqual(calls[0][calls[0].index("--port") + 1], "0")
        self.assertNotIn("--fail", calls[0])

    def test_the_mock_relay_submission_count_counts_only_inbox_files(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            self.assertEqual(E2E.mock_relay_submission_count(root), 0)
            (root / "inbox" / "2551Qv2018").mkdir(parents=True)
            (root / "inbox" / "2551Qv2018" / "one.xml").write_text("x", encoding="utf-8")
            (root / "receipts").mkdir()
            (root / "receipts" / "not-a-submission.json").write_text("{}", encoding="utf-8")
            self.assertEqual(E2E.mock_relay_submission_count(root), 1)

    def test_the_server_end_step_restarts_the_relay_accepting_without_exposing_the_token(self):
        class Response:
            status = 200

            def __enter__(self):
                return self

            def __exit__(self, *args):
                return False

        old = object()
        new = object()
        stops = []
        starts = []
        with tempfile.TemporaryDirectory() as folder:
            account = Path(folder) / "account.json"
            account.write_text(json.dumps({"access_token": "secret-access"}), encoding="utf-8")
            context = {
                "env": {E2E.ACCOUNT_FILE_VAR: str(account), "BIR_RELAY_URL": "http://127.0.0.1:51234"},
                "just": "just", "out": Path(folder), "launch_timeout": 5,
                "mock_relay_state": {"proc": old},
            }

            def start(*args, **kwargs):
                starts.append((args, kwargs))
                return new, "http://127.0.0.1:51234", Path(folder) / "mock-relay"

            log = E2E.RunLog(None, echo=False)
            with mock.patch.object(E2E.urllib.request, "urlopen", return_value=Response()) as urlopen, \
                    mock.patch.object(E2E, "start_mock_relay", side_effect=start), \
                    mock.patch.object(E2E, "stop", side_effect=lambda proc, log, what: stops.append(proc)):
                error = E2E.end_mock_session_now(context, log)
        self.assertIsNone(error)
        self.assertEqual(stops, [old])
        self.assertIs(context["mock_relay_state"]["proc"], new)
        self.assertEqual(starts[0][1]["port"], 51234)
        request = urlopen.call_args[0][0]
        self.assertEqual(request.get_header("Authorization"), "Bearer secret-access")


class SuiteTests(unittest.TestCase):
    def test_desktop_host_features_match_the_pinned_plug(self):
        self.assertEqual(E2E.DESKTOP_HOST_FEATURES, {
            "press", "scroll", "hover", "drag", "viewport", "press_within", "assert_states",
        })
        self.assertNotIn("screenshot_inline", E2E.DESKTOP_HOST_FEATURES)

    def test_the_smoke_suite_can_run(self):
        suite = E2E.load_suite("smoke")
        self.assertEqual(E2E.check_suite(suite), [])
        names = [entry["name"] for entry in suite["recipes"]]
        for flow in ("sign-up", "tax-year", "navigate", "birth-date", "money-boxes", "delete-row", "queue", "sign-out"):
            self.assertIn(flow, names)
        queue_send = next(entry for entry in suite["recipes"] if entry["name"] == "queue-send")
        self.assertTrue(queue_send["send"])
        sign_up = next(entry for entry in suite["recipes"] if entry["name"] == "sign-up")
        tax_year = next(entry for entry in suite["recipes"] if entry["name"] == "tax-year")
        delete_row = next(entry for entry in suite["recipes"] if entry["name"] == "delete-row")
        self.assertEqual(sign_up["android"], "sign-up-android.json")
        self.assertNotIn("android", tax_year)
        self.assertEqual(tax_year["phone"], "tax-year-narrow.wants")
        self.assertEqual(delete_row["phone"], "delete-row.json")
        queue = next(entry for entry in suite["recipes"] if entry["name"] == "queue")
        queue_send = next(entry for entry in suite["recipes"] if entry["name"] == "queue-send")
        self.assertEqual((queue["linux"], queue_send["linux"]), ("queue-linux.json", "queue-send-linux.json"))
        self.assertNotIn("needs_cli", queue)
        self.assertEqual(queue["send_needs_cli"], "0.4.1")
        self.assertEqual(queue["send_variants"]["windows"], "queue-after-send-windows.wants")
        self.assertEqual(queue["send_variants"]["desktop"], "queue-after-send-desktop.json")
        self.assertEqual(queue["send_variants"]["linux"], "queue-after-send-linux.json")
        self.assertEqual(queue["send_variants"]["phone"], "queue-after-send-phone.json")

    def test_the_store_screenshot_suites_keep_their_store_names(self):
        microsoft = E2E.load_suite("store-shots")
        apple = E2E.load_suite("store-shots-apple")
        self.assertEqual(E2E.check_suite(microsoft), [])
        self.assertEqual(E2E.check_suite(apple), [])
        microsoft_names = [entry["name"] for entry in microsoft["recipes"]]
        apple_names = [entry["name"] for entry in apple["recipes"]]
        self.assertIn("store-02-main", microsoft_names)
        self.assertNotIn("store-capture", microsoft_names)
        self.assertIn("store-capture", apple_names)
        self.assertNotIn("store-02-main", apple_names)
        body = (ROOT / "justfile").read_text(encoding="utf-8")
        self.assertIn('store-shots target="windows"', body)
        self.assertIn('{{quote(target)}} store-shots --accounts mock', body)
        self.assertIn('store-shots-apple target="ios"', body)
        self.assertIn('store_window_restore.py wrap {{quote(target)}} -- {{PYTHON}} scripts/store_shots_apple_run.py {{quote(target)}}', body)
        run_body = (ROOT / "scripts" / "store_shots_apple_run.py").read_text(encoding="utf-8")
        self.assertIn('"store-shots-apple", "--accounts", "mock"', run_body)

    def test_apple_ios_print_close_and_landscape_are_recipe_only(self):
        suite = E2E.load_suite("store-shots-apple")
        entries = {entry["name"]: entry for entry in suite["recipes"]}
        close = entries["store-print-close"]
        self.assertEqual((close.get("plane"), close.get("ios")), ("data", "store-print-close.json"))
        self.assertNotIn("file", close)
        landscape = entries["store-capture-landscape"]
        self.assertEqual((landscape.get("ios"), landscape.get("rotate")),
                         ("store-capture-phone-landscape.json", "landscape"))
        self.assertNotIn("file", landscape)
        self.assertIs(entries["store-orientation-start"].get("observe"), True)
        for orientation in ("store-orientation-start", "store-orientation-finish"):
            self.assertEqual(entries[orientation].get("ios"), "store-orientation.json", orientation)
            self.assertNotIn("file", entries[orientation], orientation)
        capture = (ROOT / "agent-recipes" / "e2e" / "store-capture-phone.json").read_text(encoding="utf-8")
        after = (ROOT / "agent-recipes" / "e2e" / "store-capture-phone-after-print.json").read_text(encoding="utf-8")
        self.assertNotIn('"op": "system"', capture)
        self.assertNotIn("amendedRtn", capture)
        self.assertNotIn("amendedRtn", after)
        for step in ("shot-home", "shot-library", "shot-profile", "shot-settings"):
            self.assertIn(step, after)
        close_recipe = (ROOT / "agent-recipes" / "e2e" / "store-print-close.json").read_text(encoding="utf-8")
        self.assertIn('"op": "invoke"', close_recipe)
        self.assertIn('"name": "nav.go"', close_recipe)

    def test_phone_queue_send_scrolls_the_tax_rate_choice_into_view_then_proves_it_checked(self):
        steps = E2E.recipe_steps(E2E.ROOT / "agent-recipes" / "e2e" / "queue-send-phone.json")
        ids = [step.get("id") for step in steps]
        scroll = ids.index("eoptn-scroll")
        press = ids.index("eoptn")
        checked = ids.index("eoptv")
        self.assertLess(scroll, press)
        self.assertLess(press, checked)
        self.assertEqual(steps[scroll]["op"], "scroll")
        self.assertEqual(steps[checked]["state"], "checked")

    def test_phone_queue_files_keep_the_post_item_15_scroll_before_tax_rate_sync(self):
        for file in ("queue-phone.json", "queue-send-phone.json"):
            with self.subTest(file=file):
                steps = E2E.recipe_steps(E2E.ROOT / "agent-recipes" / "e2e" / file)
                ids = [step.get("id") for step in steps]
                self.assertLess(ids.index("i15d"), ids.index("i15u"), file)
                sync = "eoptn-visible" if file == "queue-phone.json" else "eoptn-scroll"
                self.assertLess(ids.index("i15u"), ids.index(sync), file)
                scroll = steps[ids.index("i15u")]
                self.assertEqual((scroll["op"], scroll["target"], scroll["dy"]), ("scroll", "form-scroll", 600), file)
                sync_step = steps[ids.index(sync)]
                if sync == "eoptn-visible":
                    self.assertEqual((sync_step["op"], sync_step["target"], sync_step["until"]),
                                     ("scroll_until", "form-scroll", "fp-frm2551Qv2018:taxRateNA"), file)

    def test_537_ios_walkthrough_uses_scroll_until_instead_of_negative_scrolls(self):
        steps = E2E.recipe_steps(E2E.ROOT / "agent-recipes" / "e2e" / "537-ios-walkthrough-form.json")
        negative = [step["id"] for step in steps if step.get("op") == "scroll" and step.get("dy", 0) < 0]
        self.assertEqual(negative, [])
        ids = [step.get("id") for step in steps]
        self.assertEqual((steps[ids.index("eoptn-visible")]["op"], steps[ids.index("eoptn-visible")]["until"]),
                         ("scroll_until", "fp-frm2551Qv2018:taxRateNA"))
        self.assertEqual((steps[ids.index("print-top")]["op"], steps[ids.index("print-top")]["until"]),
                         ("scroll_until", "fp-print"))

    def test_switcher_cover_phone_recipes_end_by_asserting_the_open_overlay(self):
        cases = {
            "switcher-cover-confirm-phone.json": "queue-confirm",
            "switcher-cover-print-phone.json": "print-native-preview",
        }
        for file, target in cases.items():
            with self.subTest(file=file):
                steps = E2E.recipe_steps(E2E.ROOT / "agent-recipes" / "e2e" / file)
                self.assertNotIn("capture-complete", [step.get("id") for step in steps])
                last = steps[-1]
                self.assertEqual((last["op"], last["target"]), ("assert", target))
                self.assertNotEqual(last.get("exists"), False)

    def test_sign_up_resolves_the_tin_box_after_the_form_is_shown(self):
        for suite_name in ("smoke", "mbprobe", "rdo-row-press"):
            suite = E2E.load_suite(suite_name)
            entry = next(entry for entry in suite["recipes"] if entry["name"] == "sign-up")
            spec = entry["resolve"]["tin_field"]
            self.assertTrue(spec.get("before_first_use"), suite_name)
            self.assertNotIn("after", spec, suite_name)
            # Every variant of the flow, whatever its step numbering: the TIN box is looked up right before the
            # first step that uses it, and by then the start option has been clicked (choosing it can redraw the
            # form, so an id read before that click may be stale).
            variants = sorted({value for key, value in entry.items()
                               if key in ("desktop", "linux", "windows", "macos", "android", "phone", "file")
                               and isinstance(value, str)})
            self.assertTrue(variants, suite_name)
            for file in variants:
                with self.subTest(suite=suite_name, file=file):
                    path = suite["_dir"] / file
                    ids = E2E.step_ids(path)
                    used = E2E.recipe_step_params(path)
                    after = E2E.resolve_after("tin_field", spec, ids, used)
                    first_use = next(index for index, names in enumerate(used) if "tin_field" in names)
                    self.assertEqual(after, ids[first_use - 1])
                    option_steps = [index for index, names in enumerate(used) if "start_option" in names]
                    self.assertTrue(option_steps, "the variant never chooses a start option")
                    self.assertGreaterEqual(ids.index(after), max(option_steps),
                                            f"$tin_field would be read at {after}, before the last $start_option step")

    def test_a_resolve_names_after_or_before_first_use_never_both(self):
        ids, used = ["s1", "s2", "s3"], [set(), {"other"}, {"box"}]
        self.assertEqual(E2E.resolve_after("box", {"after": "s1"}, ids, used), "s1")
        self.assertEqual(E2E.resolve_after("box", {"before_first_use": True}, ids, used), "s2")
        # Used by the very first step: there is nothing to wait for, so it is resolved before the recipe starts.
        self.assertIsNone(E2E.resolve_after("box", {"before_first_use": True}, ids, [{"box"}, set(), set()]))
        self.assertIsNone(E2E.resolve_after("box", {"role": ["textbox"]}, ids, used))
        with self.assertRaises(E2E.SuiteError):
            E2E.resolve_after("box", {"after": "s1", "before_first_use": True}, ids, used)

        ui_steps = E2E.recipe_steps(ROOT / "agent-recipes" / "ui" / "ui-sign-up.wants")
        self.assertEqual([(step.get("op"), step.get("target")) for step in ui_steps[:3]], [
            ("wait_until", "setup-solo"),
            ("click", "setup-solo"),
            ("wait_until", "new-tp-name"),
        ])
        first_use = next(index for index, step in enumerate(ui_steps, 1) if "$tin_field" in json.dumps(step))
        self.assertGreater(first_use, 3)

    def test_queue_recipes_open_their_own_fresh_period_before_setup(self):
        # The period pick names the quarter by its VALUE, never by list index: the option testID is
        # `new-return-period-opt-<value>` where the value is the quarter number itself (the dropdown passes each
        # option's own value into the testID, so `-opt-2` is Q2 whatever the list holds or however it is ordered).
        # The suite's fixed tax year keeps every quarter of the year offered, so the same value picks the same
        # quarter on every date. queue and its after-send variant are the same recipe at two points of one run
        # (never both in one run), so they share quarter 2, while queue-send takes the distinct quarter 3.
        def json_open(path, opener, period):
            steps = E2E.recipe_steps(ROOT / "agent-recipes" / "e2e" / path)
            opening = [(step.get("op"), step.get("target")) for step in steps[:8]]
            self.assertEqual(opening, [
                ("click", opener),
                ("wait_until", "new-return-2551Q"),
                ("click", "new-return-2551Q"),
                ("click", "new-return-period-trigger"),
                ("wait_until", f"new-return-period-opt-{period}"),
                ("click", f"new-return-period-opt-{period}"),
                ("click", "new-return-open"),
                ("wait_until", "form-page"),
            ], path)
            return steps

        for path, opener in (("queue-desktop.json", "sb-new"), ("queue-phone.json", "nb-new"),
                             ("queue-linux.json", "nb-new"), ("queue-after-send-desktop.json", "sb-new"),
                             ("queue-after-send-phone.json", "nb-new"), ("queue-after-send-linux.json", "nb-new")):
            steps = json_open(path, opener, 2)
            check = next(i for i, step in enumerate(steps)
                         if step.get("target") == "fp-check" and step.get("op") == "press")
            precondition = steps[check + 1]
            self.assertEqual((precondition.get("op"), precondition.get("target"), precondition.get("exists")),
                             ("wait_until", "fp-pill-count", False), path)
            self.assertLess(check, next(i for i, step in enumerate(steps) if step.get("target") == "fp-queue"), path)

        for path, opener in (("queue-send-desktop.json", "sb-new"), ("queue-send-phone.json", "nb-new"),
                             ("queue-send-linux.json", "nb-new")):
            steps = json_open(path, opener, 3)
            self.assertIn(("wait_until", "fp-pill-count"), [(step.get("op"), step.get("target")) for step in steps], path)

        windows = (ROOT / "agent-recipes" / "e2e" / "queue-windows.wants").read_text(encoding="utf-8")
        self.assertLess(windows.index("click sb-new"), windows.index("click new-return-period-opt-2"))
        self.assertLess(windows.index("click new-return-period-opt-2"), windows.index("wait_until form-page"))
        self.assertLess(windows.index("click fp-check"), windows.index("wait_until fp-pill-count"))
        self.assertLess(windows.index("wait_until fp-pill-count"), windows.index("wait_until fp-queue"))
        send_windows = (ROOT / "agent-recipes" / "e2e" / "queue-send-windows.wants").read_text(encoding="utf-8")
        self.assertLess(send_windows.index("click sb-new"), send_windows.index("click new-return-period-opt-3"))
        self.assertLess(send_windows.index("click new-return-period-opt-3"), send_windows.index("wait_until form-page"))
        after_windows = (ROOT / "agent-recipes" / "e2e" / "queue-after-send-windows.wants").read_text(encoding="utf-8")
        self.assertLess(after_windows.index("click sb-new"), after_windows.index("click new-return-period-opt-2"))
        self.assertLess(after_windows.index("click new-return-period-opt-2"), after_windows.index("wait_until form-page"))
        self.assertLess(after_windows.index("click fp-check"), after_windows.index("wait_until fp-pill-count"))
        self.assertLess(after_windows.index("wait_until fp-pill-count"), after_windows.index("wait_until fp-queue"))

    def test_android_queue_hides_the_keyboard_after_typing_and_money_boxes_waits_ready(self):
        for android_file in ("queue-android.json", "queue-send-android.json", "queue-after-send-android.json"):
            steps = E2E.recipe_steps(ROOT / "agent-recipes" / "e2e" / android_file)
            email_type = next(i for i, step in enumerate(steps) if step.get("id") == "s22")
            self.assertEqual((steps[email_type + 1].get("op"), steps[email_type + 1].get("action")),
                             ("system", "keyboard_hide"), android_file)
            hides = [step for step in steps if step.get("op") == "system" and step.get("action") == "keyboard_hide"]
            expected = 6 if android_file == "queue-android.json" else 2
            self.assertEqual(len(hides), expected, android_file)
        for linux_file in ("queue-linux.json", "queue-send-linux.json"):
            linux_steps = E2E.recipe_steps(ROOT / "agent-recipes" / "e2e" / linux_file)
            self.assertNotIn("system", [step.get("op") for step in linux_steps], linux_file)
        money = E2E.recipe_steps(ROOT / "agent-recipes" / "e2e" / "money-boxes-paced-phone.json")
        self.assertEqual((money[0].get("op"), money[0].get("target"), money[0].get("timeout_ms")),
                         ("wait_until", "fp-frm2551Qv2018:amendedRtn_1", 8000))
        self.assertEqual((money[1].get("op"), money[1].get("target")),
                         ("click", "fp-frm2551Qv2018:amendedRtn_1"))

    def test_android_queue_picks_the_rdo_in_view_before_it_scrolls_on(self):
        # Choosing Part I brings its card to the top of the page, with the RDO box in view. The RDO and the ZIP code are
        # picked there, once the sheet's rows and any message are gone, and only then does the page scroll on. The
        # sheet's own node stays in the tree when it is closed. The suite entry allows no scroll on Android.
        steps = E2E.recipe_steps(ROOT / "agent-recipes" / "e2e" / "queue-android.json")
        ids = [step.get("id") for step in steps]
        self.assertEqual(ids[ids.index("s16") + 1:ids.index("rdo1") + 1], ["rdo0a", "rdo0b", "rdo1"])
        for step_id, target in (("rdo0a", "fp-section-1"), ("rdo0b", "toast")):
            step = steps[ids.index(step_id)]
            self.assertEqual((step.get("op"), step.get("target"), step.get("exists")), ("wait_until", target, False))
        self.assertLess(ids.index("zip3"), ids.index("s17"))
        self.assertLess(ids.index("s17"), ids.index("s19"))
        # The scroll before Item 15 is short, so the box stops below the Part II header that stays at the top.
        self.assertEqual(steps[ids.index("i15t")].get("dy"), 300)
        # The picture right before the press on Item 15 shows where the box is and what is over it.
        self.assertTrue(steps[ids.index("i15c") - 1].get("screenshot"))
        entry = next(entry for entry in E2E.load_suite("smoke")["recipes"] if entry["name"] == "queue")
        self.assertEqual(set(entry["may_scroll"]), {"linux"})

    def test_every_queue_variant_fills_item_15_before_check(self):
        # Each queue rehearsal opens its own fresh 2551Q return, where Item 15 (creditable percentage tax withheld)
        # starts empty and is required: Check would leave "1 item needs attention" and the recipe would stop at its
        # `fp-pill-count --absent` wait. On main the queue ran on money-boxes' return, which had filled it.
        suite = E2E.load_suite("smoke")
        for name in ("queue", "queue-send"):
            entry = next(entry for entry in suite["recipes"] if entry["name"] == name)
            files = sorted(set(E2E.entry_files(entry)))
            self.assertTrue(files, name)
            for file in files:
                with self.subTest(recipe=name, file=file):
                    steps = E2E.recipe_steps(suite["_dir"] / file)
                    text = [json.dumps(step) for step in steps]
                    check = next(i for i, step in enumerate(text) if "fp-check" in step)
                    # A money box takes a value only once focused and typed into (a set_value on a box never
                    # focused leaves it empty), and the saved-answer toast can cover the Part II header.
                    clicks = [i for i, step in enumerate(text)
                              if "fp-frm2551Qv2018:txt15" in step and '"click"' in step]
                    types = [i for i, step in enumerate(text)
                             if "fp-frm2551Qv2018:txt15" in step and '"type"' in step]
                    toast = [i for i, step in enumerate(text)
                             if '"toast"' in step and ("absent" in step or '"exists": false' in step)]
                    part2 = next(i for i, step in enumerate(text)
                                 if "fp-part-2-toggle" in step or "fp-nav-2" in step)
                    self.assertTrue(toast and toast[-1] < part2, f"{file} waits for the toast before Part II")
                    self.assertTrue(clicks and types and clicks[0] < types[0] < check,
                                    f"{file} clicks then types Item 15 before Check")

    def test_profile_facts_recipe_seeds_the_validating_2551q_profile_on_the_data_plane(self):
        # #451: queue and queue-send open fresh past-deadline 2551Q returns. A data-plane fixture
        # writes the taxpayer's year facts after tax-year creates the year, so no window recipe
        # depends on the one-shot profile-answer cards being present.
        suite = E2E.load_suite("smoke")
        order = [entry["name"] for entry in suite["recipes"]]
        self.assertLess(order.index("tax-year"), order.index("profile-facts"))
        self.assertLess(order.index("profile-facts"), order.index("queue-send"))
        entry = next(entry for entry in suite["recipes"] if entry["name"] == "profile-facts")
        self.assertEqual((entry.get("file"), entry.get("plane"), entry.get("required")),
                         ("profile-facts.wants", "data", True))
        steps = E2E.recipe_steps(suite["_dir"] / entry["file"])
        self.assertEqual(len(steps), 1)
        step = steps[0]
        self.assertEqual((step.get("op"), step.get("name")), ("invoke", "profile.save"))
        args = dict(token.split("=", 1) for token in step["tokens"][1:])
        self.assertEqual(args.get("tin"), "$tin")
        self.assertEqual(args.get("year"), "$year")
        for name, value in {
            "tax_classification": "SelfEmployed",
            "income_tax_election": "EightPercent",
            "eopt_tier": "Micro",
            "business_start_date": "2020-01-01",
        }.items():
            self.assertEqual(args.get(name), value, name)
        self.assertIn("line_of_business", args)

    def test_activate_own_tin_recipe_runs_before_queue_send(self):
        # The smoke sign-up creates the person's own TIN, and queue-send can use it only after
        # activate_tin. One shared window recipe presses the taxpayer page action before every
        # queue-send variant; the suite opts into the mock's immediate approval of that added TIN.
        suite = E2E.load_suite("smoke")
        self.assertIs(suite.get("mock_approve_added_tins"), True)
        order = [entry["name"] for entry in suite["recipes"]]
        self.assertLess(order.index("profile-facts"), order.index("activate-own-tin"))
        self.assertLess(order.index("activate-own-tin"), order.index("queue-send"))
        entry = next(entry for entry in suite["recipes"] if entry["name"] == "activate-own-tin")
        self.assertEqual((entry.get("file"), entry.get("required")), ("activate-own-tin.wants", True))
        steps = E2E.recipe_steps(suite["_dir"] / entry["file"])
        actions = [(step.get("op"), step.get("target")) for step in steps]
        self.assertEqual(actions, [
            ("click", "tp-tabs-profile"),
            ("wait_until", "tp-verification-activate"),
            ("press", "tp-verification-activate"),
            ("wait_until", "tp-verification-activate"),
            ("wait_until", "tp-header-tin-status-state"),
        ])
        self.assertIn("--absent", steps[3]["tokens"])
        self.assertIn("--name", steps[4]["tokens"])
        self.assertIn("Verified", steps[4]["tokens"])

    def test_queue_variants_do_not_answer_one_shot_profile_cards(self):
        # The cards are absent once the fixture above has saved the facts; clicking them was the
        # workaround #451 removes, and it is fatal when the card does not render.
        suite = E2E.load_suite("smoke")
        needles = ("fp-ask-tax_classification", "fp-ask-eopt_tier", "fp-ask-business_start_date",
                   "fp-set-profile-business_start_date", "fp-set-profile-income_tax_election",
                   "fp-election-eight_percent", "fp-election-save",
                   "tp-branch-business_start_date", "tp-fact-income_tax_election")
        for name in ("queue", "queue-send"):
            entry = next(entry for entry in suite["recipes"] if entry["name"] == name)
            files = sorted(set(E2E.entry_files(entry)))
            self.assertTrue(files, name)
            for file in files:
                with self.subTest(recipe=name, file=file):
                    text = (suite["_dir"] / file).read_text(encoding="utf-8")
                    for needle in needles:
                        self.assertNotIn(needle, text, f"{file}: {needle}")

    def test_after_send_queue_variants_skip_the_one_shot_profile_cards(self):
        base = ROOT / "agent-recipes" / "e2e"
        for file in ("queue-after-send-desktop.json", "queue-after-send-linux.json", "queue-after-send-phone.json",
                     "queue-after-send-android.json"):
            with self.subTest(file=file):
                text = (base / file).read_text(encoding="utf-8")
                self.assertNotIn("fp-set-profile-income_tax_election", text)
                self.assertNotIn("fp-election-eight_percent", text)
                self.assertNotIn("fp-election-save", text)
        windows = (base / "queue-after-send-windows.wants").read_text(encoding="utf-8")
        self.assertNotIn("fp-ask-tax_classification-choices", windows)
        self.assertNotIn("fp-ask-eopt_tier-choices", windows)
        for file in ("queue-desktop.json", "queue-linux.json", "queue-phone.json", "queue-android.json"):
            text = (base / file).read_text(encoding="utf-8")
            self.assertNotIn("fp-set-profile-income_tax_election", text, file)
            self.assertNotIn("fp-election-eight_percent", text, file)
            self.assertNotIn("fp-election-save", text, file)
        fresh_windows = (base / "queue-windows.wants").read_text(encoding="utf-8")
        self.assertNotIn("fp-ask-tax_classification-choices", fresh_windows)
        self.assertNotIn("fp-ask-eopt_tier-choices", fresh_windows)

    def test_linux_queue_files_are_the_android_files_minus_keyboard_hide(self):
        for android_file, linux_file in (("queue-android.json", "queue-linux.json"),
                                         ("queue-send-android.json", "queue-send-linux.json"),
                                         ("queue-after-send-android.json", "queue-after-send-linux.json")):
            with self.subTest(linux=linux_file):
                strip = with_the_linux_scroll_to_item_15 if android_file == "queue-android.json" else without_profile_picker_steps
                assert_minus_keyboard_hide_equals(self, android_file, linux_file, also_strip=strip)

    def test_ios_keyboard_hide_is_a_needs_or_removed_per_recipe(self):
        suite = E2E.load_suite("smoke")
        for name in ("queue", "queue-send"):
            entry = next(entry for entry in suite["recipes"] if entry["name"] == name)
            self.assertNotIn("ios", entry.get("needs_feature") or {}, name)
        for phone_file in ("queue-phone.json", "queue-send-phone.json", "queue-after-send-phone.json"):
            steps = E2E.recipe_steps(ROOT / "agent-recipes" / "e2e" / phone_file)
            self.assertNotIn("keyboard_hide",
                             [step.get("action") for step in steps if step.get("op") == "system"], phone_file)
        money = next(entry for entry in suite["recipes"] if entry["name"] == "money-boxes")
        self.assertNotIn("ios", money)
        self.assertEqual((money.get("needs_feature") or {}).get("ios"), "system.keyboard_hide")
        ios_path = ROOT / "agent-recipes" / "e2e" / "money-boxes-paced-ios.json"
        self.assertFalse(ios_path.exists(), "the unproven iOS money-box variant stays cut")
        self.assertEqual((money.get("may_scroll") or {}).get("linux"), ["s10"])
        self.assertIn("844 px viewport", (money.get("may_scroll_reason") or {}).get("linux", ""))
        self.assertEqual(E2E.check_suite(suite), [])

    def test_sheet_press_has_a_phone_variant_that_waits_for_the_form(self):
        suite = E2E.load_suite("smoke")
        entry = next(entry for entry in suite["recipes"] if entry["name"] == "sheet-press")
        self.assertEqual(entry.get("phone"), "sheet-press-phone.json")
        self.assertIn("floating section bar", (entry.get("may_scroll_reason") or {}).get("phone", ""))
        steps = E2E.recipe_steps(ROOT / "agent-recipes" / "e2e" / "sheet-press-phone.json")
        self.assertEqual((steps[0].get("op"), steps[0].get("target"), steps[0].get("timeout_ms")),
                         ("wait_until", "form-page", 20000))
        ids=[step.get("id") for step in steps]
        self.assertLess(ids.index("s2"), ids.index("s2a"))
        self.assertEqual((steps[ids.index("s2a")].get("op"), steps[ids.index("s2a")].get("target")),
                         ("wait_until", "fp-row-drpATC1-0"))
        self.assertIn(("click", "fp-table-drpATC1-done"),
                      [(step.get("op"), step.get("target")) for step in steps])

    def test_delete_row_navigates_to_schedule_one_before_resolving_its_table(self):
        suite = E2E.load_suite("smoke")
        entry = next(entry for entry in suite["recipes"] if entry["name"] == "delete-row")
        self.assertEqual((entry["desktop"], entry["linux"], entry["phone"]),
                         ("delete-row-desktop.json", "delete-row.json", "delete-row.json"))
        spec = entry["resolve"]["table"]
        self.assertEqual(spec.get("after"), "s3")
        for file, opener in (("delete-row-desktop.json", "sb-new"), ("delete-row.json", "nb-new")):
            recipe = json.loads((ROOT / "agent-recipes" / "e2e" / file).read_text(encoding="utf-8"))
            self.assertIn("table", recipe["params"], file)
            steps = E2E.recipe_steps(ROOT / "agent-recipes" / "e2e" / file)
            self.assertEqual((steps[0].get("op"), steps[0].get("target")), ("click", opener), file)
            self.assertIn(("click", "new-return-period-opt-1"),
                          [(step.get("op"), step.get("target")) for step in steps[:8]], file)
            exposed = next(i for i, step in enumerate(steps) if step.get("id") == "s1")
            self.assertEqual([(step.get("id"), step.get("op"), step.get("target"))
                              for step in steps[exposed:exposed + 3]], [
                ("s1", "scroll", "form-scroll"),
                ("s2", "click", "fp-part-4-toggle"),
                ("s3", "scroll", "form-scroll"),
            ], file)
            for step in steps[:exposed + 3]:
                self.assertNotIn("$table", json.dumps(step), file)
            self.assertEqual((steps[exposed + 4].get("op"), steps[exposed + 4].get("target")),
                             ("click", "$table-add"), file)

    def test_problems_are_named(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "send.wants", "click fp-queue\n")
            write(folder, "secret.wants", "type login-password hunter2\n")
            write(folder, "param.wants", "click $missing\n")
            write(folder, "paced.json", json.dumps({"name": "p", "steps": [
                {"id": "a", "op": "type", "target": "x", "text": "1", "key_delay_ms": 80}]}))
            write(folder, "clicky.json", json.dumps({"name": "c", "steps": [
                {"id": "a", "op": "click", "target": "x", "key_delay_ms": 80}]}))
            suite = suite_of(folder, [
                {"name": "a", "file": "send.wants"},
                {"name": "b", "file": "secret.wants"},
                {"name": "c", "file": "param.wants"},
                {"name": "d", "file": "paced.json"},
                {"name": "e", "file": "clicky.json", "needs_cli": "0.4.1", "fallback": "send.wants", "send": True},
                {"name": "f", "file": "send.wants", "send": True, "send_variants": {"desktop": "paced.json"}},
                {"name": "a", "file": "nowhere.wants"},
            ])
            problems = "\n".join(E2E.check_suite(suite))
        for expected in ("a send step", "password", "$missing", "mark it \"needs_cli\"",
                         "mark it \"send_needs_cli\"", "only type is paced", "unique name", "does not exist"):
            self.assertIn(expected, problems)

    def test_a_json_recipe_declares_every_placeholder_for_the_pinned_cli(self):
        recipe = {"v": 1, "name": "late-json", "steps": [
            {"id": "add", "op": "click", "target": "$table-add"},
        ]}
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "late.json", json.dumps(recipe))
            suite = suite_of(folder, [{"name": "late", "file": "late.json", "resolve": {
                "table": {"id_regex": "^(fp-table-.+)-add$", "group": 1}}}])
            problems = "\n".join(E2E.check_suite(suite))
            self.assertIn("placeholder $table is not declared in recipe.params", problems)

            for params in (["table"], [{"name": "table"}]):
                declared = {**recipe, "params": params}
                write(folder, "late.json", json.dumps(declared))
                suite = suite_of(folder, [{"name": "late", "file": "late.json", "resolve": {
                    "table": {"id_regex": "^(fp-table-.+)-add$", "group": 1}}}])
                self.assertNotIn("not declared in recipe.params", "\n".join(E2E.check_suite(suite)), params)

            unused = {**recipe, "params": ["table", "unused"]}
            write(folder, "late.json", json.dumps(unused))
            suite = suite_of(folder, [{"name": "late", "file": "late.json", "resolve": {
                "table": {"id_regex": "^(fp-table-.+)-add$", "group": 1}}}])
            self.assertIn("param `unused` is declared but no step uses $unused", "\n".join(E2E.check_suite(suite)))

    def test_state_assertions_and_press_within_pass_the_desktop_feature_check(self):
        recipe = {"v": 1, "name": "features", "steps": [
            {"id": "w", "op": "wait_until", "target": "x", "state": "checked", "timeout_ms": 1000},
            {"id": "p", "op": "press", "target": "x", "within": {"x": 1, "y": 1}},
            {"id": "l", "op": "long_press", "target": "x", "within": {"x": 1, "y": 1}},
        ]}
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "features.json", json.dumps(recipe))
            suite = suite_of(folder, [{"name": "features", "desktop": "features.json"}])
            self.assertEqual(E2E.check_suite(suite), [])

            inline = {"v": 1, "name": "inline", "steps": [
                {"id": "shot", "op": "screenshot", "inline": True},
            ]}
            write(folder, "inline.json", json.dumps(inline))
            suite = suite_of(folder, [{"name": "inline", "desktop": "inline.json"}])
            self.assertIn("screenshot_inline", "\n".join(E2E.check_suite(suite)))

    def test_a_feature_step_is_not_mapped_to_a_host_that_lacks_it(self):
        recipe = {"v": 1, "name": "narrow-queue", "steps": [
            {"id": "s22", "op": "type", "target": "fp-txtEmail#occurrence-1", "text": "e2e@example.com"},
            {"id": "s22h", "op": "system", "action": "keyboard_hide"},
        ]}
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "narrow.json", json.dumps(recipe))
            suite = suite_of(folder, [{"name": "queue", "linux": "narrow.json", "phone": "narrow.json"}])
            problems = "\n".join(E2E.check_suite(suite))
            self.assertIn("narrow.json: step s22h needs system.keyboard_hide", problems)
            self.assertIn("linux", problems)

            suite = suite_of(folder, [{"name": "queue", "ios": "narrow.json", "phone": "narrow.json"}])
            problems = "\n".join(E2E.check_suite(suite))
            self.assertIn("narrow.json: step s22h needs system.keyboard_hide", problems)
            self.assertIn("ios", problems)

            suite = suite_of(folder, [{"name": "queue", "android": "narrow.json", "phone": "narrow.json"}])
            problems = "\n".join(E2E.check_suite(suite))
            self.assertIn("which ios phone hosts do not list", problems)
            self.assertNotIn("which android phone hosts do not list", problems)

            suite = suite_of(folder, [{"name": "queue", "android": "narrow.json", "phone": "narrow.json",
                                       "needs_feature": {"ios": "system.keyboard_hide"}}])
            self.assertNotIn("system.keyboard_hide", "\n".join(E2E.check_suite(suite)))

            gated = {"name": "queue", "linux": "narrow.json", "needs_feature": {"linux": "system.keyboard_hide"},
                     "fallback": "plain.wants"}
            write(folder, "plain.wants", "click fp-check\n")
            suite = suite_of(folder, [gated])
            self.assertNotIn("system.keyboard_hide", "\n".join(E2E.check_suite(suite)))

            bad_fallback = {"v": 1, "name": "bad-fallback", "steps": [
                {"id": "hide", "op": "system", "action": "keyboard_hide"},
            ]}
            write(folder, "bad-fallback.json", json.dumps(bad_fallback))
            gated = {"name": "queue", "linux": "narrow.json", "needs_feature": {"linux": "system.keyboard_hide"},
                     "fallback": "bad-fallback.json"}
            suite = suite_of(folder, [gated])
            problems = "\n".join(E2E.check_suite(suite))
            self.assertIn("bad-fallback.json: step hide needs system.keyboard_hide", problems)

    def test_a_step_that_scrolled_without_may_scroll_fails(self):
        # The plug scrolls an occluded press's target clear and retries (#28): a step written to fail when a layout
        # moved its target under something could pass that way, so it fails unless the suite allows it.
        phone = {"target": "android", "form_factor": "phone"}
        receipt = {"ok": True, "steps": [
            {"id": "s13", "ok": True, "result": {"changed": True}},
            {"id": "s14", "ok": True, "result": {"scrolled": 1}},
        ]}
        scrolled, failure = E2E.scroll_check(receipt, {"name": "money-boxes"}, phone)
        self.assertEqual(scrolled, {"s14": 1})
        self.assertEqual(failure, ("s14", "this step scrolled 1 time(s) to reach its target; add 's14' to this suite "
                                          "entry's \"may_scroll\" if that is intended"))

    def test_a_step_allowed_to_scroll_passes_and_its_count_is_recorded(self):
        phone = {"target": "android", "form_factor": "phone"}
        receipt = {"ok": True, "steps": [{"id": "s14", "ok": True, "result": {"scrolled": 2}}]}
        for may_scroll in (["s14"], {"phone": ["s14"]}, {"android": ["s14"]}):
            with self.subTest(may_scroll=may_scroll):
                scrolled, failure = E2E.scroll_check(receipt, {"may_scroll": may_scroll}, phone)
                self.assertEqual((scrolled, failure), ({"s14": 2}, None))
        # Allowed on a phone is not allowed on a desktop.
        desktop = {"target": "macos", "form_factor": "desktop"}
        self.assertIsNotNone(E2E.scroll_check(receipt, {"may_scroll": {"phone": ["s14"]}}, desktop)[1])

    def test_a_step_refused_after_scrolling_records_its_scrolls(self):
        # The plug answers only an error then ("occluded_by: 9 after 2 scroll(s) towards the middle"): the count is
        # read from it, so a failed step's scrolls show in the report too.
        context = {"target": "android", "form_factor": "phone"}
        receipt = {"ok": False, "steps": [
            {"id": "s5", "ok": False, "error": "occluded_by: cover after 2 scroll(s) towards the middle"},
        ]}
        self.assertEqual(E2E.scroll_check(receipt, {"may_scroll": ["s5"]}, context), ({"s5": 2}, None))
        self.assertEqual(E2E.scroll_check(receipt, {}, context)[0], {"s5": 2})
        refused = {"ok": False, "steps": [{"id": "s5", "ok": False, "error": "occluded_by: cover"}]}
        self.assertEqual(E2E.scroll_check(refused, {}, context), ({}, None))

    def test_a_step_that_did_not_scroll_is_untouched(self):
        context = {"target": "linux", "form_factor": "desktop"}
        for result in (None, {}, {"changed": True}, {"scrolled": 0}, {"scrolled": True}, "text"):
            with self.subTest(result=result):
                receipt = {"ok": True, "steps": [{"id": "s1", "ok": True, "result": result}]}
                self.assertEqual(E2E.scroll_check(receipt, {}, context), ({}, None))
        self.assertEqual(E2E.scroll_check(None, {}, context), ({}, None))

    def test_an_unapproved_scroll_failure_saves_evidence(self):
        class FakeDriver:
            def run(self, *args, timeout=600):
                if args and args[0] == "screenshot":
                    out = Path(args[args.index("--out") + 1])
                    out.write_bytes(b"\x89PNG")
                    return 0, "", ""
                return 1, "", "unexpected"

            def snapshot(self):
                return {"tree": {"nodes": [{"id": "root", "role": "window"}]}}

        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            path = write(folder, "scroll.wants", "click save\n")
            out = folder / "out"
            out.mkdir()
            recipe_out = out / "01-scroll"
            recipe_out.mkdir()
            log = E2E.RunLog(out / "run.log", echo=False)
            receipt = {"ok": True, "steps": [{"id": "s1", "ok": True, "result": {"scrolled": 1}}]}
            result = E2E.finish_recipe(
                {"name": "scroll"}, {"name": "scroll"}, path, 0, "", "", receipt, None, 0,
                {"target": "linux", "form_factor": "desktop"}, FakeDriver(), log, recipe_out)
            self.assertEqual(result["status"], "fail")
            self.assertEqual(result["error_code"], "scrolled")
            self.assertTrue((recipe_out / "failure.png").exists())
            self.assertTrue((recipe_out / "failure-tree.json").exists())
            self.assertEqual(result["screenshot"], str(recipe_out / "failure.png"))
            self.assertEqual(result["tree"], str(recipe_out / "failure-tree.json"))

    def test_an_android_pass_keeps_a_final_png_except_at_the_sign_in_boundary(self):
        class FakeDriver:
            def run(self, *args, timeout=600):
                if args and args[0] == "screenshot":
                    Path(args[args.index("--out") + 1]).write_bytes(b"\x89PNG")
                    return 0, "", ""
                return 1, "", "unexpected"

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            recipe = write(root, "pass.wants", "click save\n")
            log = E2E.RunLog(root / "run.log", echo=False)
            for sign_in, expected in ((False, True), (True, False)):
                with self.subTest(sign_in=sign_in):
                    folder = root / ("signin" if sign_in else "plain")
                    folder.mkdir()
                    result = E2E.finish_recipe(
                        {"name": "x"}, {"name": "x", "sign_in": sign_in}, recipe, 0, "", "",
                        {"ok": True, "steps": []}, None, 0,
                        {"target": "android", "form_factor": "phone"}, FakeDriver(), log, folder)
                    self.assertEqual(result["status"], "pass")
                    self.assertEqual((folder / "final.png").exists(), expected)
                    self.assertEqual("final_png" in result, expected)

    def test_an_unwritable_failure_tree_is_recorded_and_the_run_continues(self):
        class FakeDriver:
            def run(self, *args, timeout=600):
                if args and args[0] == "screenshot":
                    Path(args[args.index("--out") + 1]).write_bytes(b"\x89PNG")
                    return 0, "", ""
                return 1, "", "unexpected"

            def snapshot(self):
                return {"tree": {"nodes": []}}

        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            log = E2E.RunLog(folder / "run.log", echo=False)
            result = {}

            def unwritable(self, *args, **kwargs):
                raise OSError("disk full")

            with mock.patch.object(Path, "write_text", unwritable):
                E2E.capture_failure_evidence(result, folder, FakeDriver(), log)
            self.assertTrue((folder / "failure.png").exists())
            self.assertEqual(result["screenshot"], str(folder / "failure.png"))
            self.assertNotIn("tree", result)
            self.assertIn("disk full", result["evidence_error"])

    def test_may_scroll_names_steps_its_recipes_have(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "press.json", json.dumps({"name": "p", "steps": [
                {"id": "s14", "op": "click", "target": "x"}]}))
            good = suite_of(folder, [{"name": "p", "phone": "press.json", "may_scroll": {"phone": ["s14"]}}])
            self.assertEqual(E2E.check_suite(good), [])
            for may_scroll, expected in (({"phone": ["s99"]}, "may_scroll names 's99'"),
                                         ({"phone": "s14"}, "may_scroll is a list of step ids"),
                                         (True, "may_scroll is a list of step ids")):
                suite = suite_of(folder, [{"name": "p", "phone": "press.json", "may_scroll": may_scroll}])
                self.assertIn(expected, "\n".join(E2E.check_suite(suite)))

    def test_a_parameter_used_at_or_before_its_after_step_is_refused_by_check(self):
        cases = [
            ("click $table-add\nclick expose-table\nclick $table-delete\n", "s1"),
            ("click expose-table\nclick $table-add\n", "s2"),
        ]
        for text, used_at in cases:
            with self.subTest(used_at=used_at), tempfile.TemporaryDirectory() as folder:
                write(folder, "late.wants", text)
                suite = suite_of(folder, [{"name": "late", "file": "late.wants", "resolve": {
                    "table": {"id_regex": "^(fp-table-.+)-add$", "group": 1, "after": "s2"}}}])
                problems = "\n".join(E2E.check_suite(suite))
            self.assertIn(f"uses $table at {used_at}, at or before its resolve's after step s2", problems)

    def test_a_json_after_that_cuts_a_needs_edge_is_refused_by_check(self):
        recipe = {"v": 1, "name": "cut", "params": ["table"], "steps": [
            {"id": "expose", "op": "click", "target": "expose-table"},
            {"id": "prepare", "op": "click", "target": "prepare-table"},
            {"id": "use", "op": "click", "target": "$table-add", "needs": ["prepare"]},
        ]}
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "cut.json", json.dumps(recipe))
            suite = suite_of(folder, [{"name": "cut", "file": "cut.json", "resolve": {
                "table": {"id_regex": "^(fp-table-.+)-add$", "group": 1, "after": "prepare"}}}])
            problems = "\n".join(E2E.check_suite(suite))
            self.assertIn("$table resolves after 'prepare', cutting the needs edge prepare -> use", problems)

            suite = suite_of(folder, [{"name": "cut", "file": "cut.json", "resolve": {
                "table": {"id_regex": "^(fp-table-.+)-add$", "group": 1, "after": "expose"}}}])
            self.assertEqual(E2E.check_suite(suite), [])

    def test_variants_and_fallbacks_follow_the_host(self):
        entry = {"name": "m", "desktop": "d.json", "phone": "p.json", "windows": "w.json", "linux": "narrow.json",
                 "needs_cli": "0.4.1", "needs_feature": {"phone": "software_keyboard"}, "fallback": "plain.wants"}
        base = {"features": [], "allow_send": False, "env": {}}
        cases = [
            ({"target": "macos", "form_factor": "desktop", "cli_version": "0.4.1"}, "d.json", None),
            ({"target": "windows", "form_factor": "desktop", "cli_version": "0.4.1"}, "w.json", None),
            # The Linux window opens 420 px wide: a desktop host showing the narrow layout takes its own variant.
            ({"target": "linux", "form_factor": "desktop", "cli_version": "0.4.1"}, "narrow.json", None),
            ({"target": "macos", "form_factor": "desktop", "cli_version": "0.4.0"}, "plain.wants", "fallback"),
            ({"target": "ios", "form_factor": "phone", "cli_version": "0.4.1"}, "plain.wants", "fallback"),
            ({"target": "ios", "form_factor": "phone", "cli_version": "0.4.1", "features": ["software_keyboard"]},
             "p.json", None),
        ]
        for context, file, note in cases:
            got_file, got_note, status = E2E.plan_entry(entry, {}, {**base, **context})
            self.assertEqual(got_file, file, context)
            self.assertIsNone(status)
            self.assertEqual(bool(got_note and got_note.startswith(note or "")), bool(note), (context, got_note))
        bare = {key: value for key, value in entry.items() if key != "fallback"}
        file, note, status = E2E.plan_entry(bare, {}, {**base, "target": "linux", "form_factor": "desktop",
                                                       "cli_version": "0.4.0"})
        self.assertEqual((file, status), (None, "needs"))
        self.assertIn("needs gpui-agent-cli 0.4.1", note)
        self.assertEqual(E2E.plan_entry({"name": "x", "desktop": "d"}, {}, {**base, "target": "ios",
                                                                         "form_factor": "phone"})[2], "skipped")
        multi = {"name": "multi", "file": "x.wants", "needs_feature": ["software_keyboard", "press_within"]}
        phone = {"target": "ios", "form_factor": "phone", "cli_version": "0.4.1"}
        self.assertEqual(E2E.plan_entry(multi, {}, {**base, **phone, "features": []})[2], "needs")
        self.assertEqual(E2E.plan_entry(multi, {}, {**base, **phone, "features": ["software_keyboard"]})[2], "needs")
        self.assertEqual(E2E.plan_entry(multi, {}, {**base, **phone,
                                                    "features": ["software_keyboard", "press_within"]}),
                         ("x.wants", None, None))
        # Any target may have its own file (Android's sign-up has no picker sheets), and a fallback may differ by form factor.
        own = {"name": "s", "desktop": "d.wants", "phone": "p.json", "android": "a.wants"}
        self.assertEqual(E2E.plan_entry(own, {}, {**base, "target": "android", "form_factor": "phone"})[0], "a.wants")
        self.assertEqual(E2E.plan_entry(own, {}, {**base, "target": "ios", "form_factor": "phone"})[0], "p.json")
        split = {**entry, "fallback": {"phone": "phone.json", "file": "plain.wants"}}
        for target, factor, file in (("android", "phone", "phone.json"), ("macos", "desktop", "plain.wants")):
            self.assertEqual(E2E.plan_entry(split, {}, {**base, "target": target, "form_factor": factor,
                                                        "cli_version": "0.4.0"})[0], file, target)
        self.assertEqual(sorted(E2E.entry_files(own)), ["a.wants", "d.wants", "p.json"])

        conditional = {"name": "queue", "windows": "fresh.wants",
                       "send_variants": {"windows": "after-send.wants", "desktop": "after-send-desktop.json"}}
        host = {**base, "target": "windows", "form_factor": "desktop", "cli_version": "0.4.1"}
        self.assertEqual(E2E.plan_entry(conditional, {}, host)[0], "fresh.wants")
        self.assertEqual(E2E.plan_entry(conditional, {}, {**host, "allow_send": True})[0], "after-send.wants")
        self.assertEqual(sorted(E2E.entry_files(conditional)), ["after-send-desktop.json", "after-send.wants", "fresh.wants"])

        conditional["send_needs_cli"] = "0.4.1"
        old_host = {**host, "cli_version": "0.4.0"}
        self.assertEqual(E2E.plan_entry(conditional, {}, old_host),
                         ("fresh.wants", None, None))
        file, note, status = E2E.plan_entry(conditional, {}, {**old_host, "allow_send": True})
        self.assertEqual((file, status), (None, "needs"))
        self.assertIn("needs gpui-agent-cli 0.4.1", note)

    def test_a_run_checks_features_from_the_window_hello(self):
        recipe = {"v": 1, "name": "within", "steps": [
            {"id": "p", "op": "press", "target": "x", "within": {"x": 1, "y": 1}},
        ]}
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            write(folder, "within.json", json.dumps(recipe))
            suite_path = write(folder, "s.json", json.dumps({
                "v": 1, "recipes": [{"name": "within", "file": "within.json"}],
            }))
            args = SimpleNamespace(
                suite=str(suite_path), target="macos", db=str(folder / "run.db"), out=str(folder / "out"),
                addr="127.0.0.1:1", no_launch=False, keep_data=False, allow_send=False, only=[], record=False,
                form_factor=None, launch_timeout=1, reply_timeout_ms=None, cli="gpui-agent", just="just",
            )
            hello = {"ready": True, "platform": "macos", "os": "macos",
                     "features": ["press", "scroll", "hover", "drag", "viewport"]}
            with mock.patch.object(E2E, "launch", return_value=None), \
                    mock.patch.object(E2E, "wait_for", side_effect=[hello, True]), \
                    mock.patch.object(E2E, "app_database", return_value="test"), \
                    mock.patch.object(E2E, "installed_cli_version", return_value="0.5.0"), \
                    mock.patch.object(E2E, "git_head", return_value="test"), \
                    mock.patch.object(E2E, "run_entry") as run_entry:
                with self.assertRaises(E2E.SuiteError) as raised:
                    E2E.run(args)
            self.assertIn("press_within", str(raised.exception))
            run_entry.assert_not_called()

    def test_live_feature_check_respects_only_and_plan_entry(self):
        """`android-420 --only setup-start` never runs money-home, so its host-gated system steps are not preflighted."""
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            args = SimpleNamespace(
                suite=str(ROOT / "agent-recipes" / "e2e" / "android-420.json"), target="android",
                db=str(folder / "run.db"), out=str(folder / "out"), addr="127.0.0.1:1", no_launch=False,
                keep_data=False, allow_send=False, only=["setup-start"], record=False, form_factor=None,
                launch_timeout=1, reply_timeout_ms=None, cli="gpui-agent", just="just",
            )
            hello = {"ready": True, "platform": "mobile", "os": "android",
                     "features": ["press", "scroll", "hover", "drag", "viewport"]}
            result = {"name": "setup-start", "status": "pass", "ms": 1, "note": None, "file": None}
            with mock.patch.object(E2E, "assert_android_dev_env_not_mock"), \
                    mock.patch.object(E2E, "fresh_android"), \
                    mock.patch.object(E2E, "launch", return_value=None), \
                    mock.patch.object(E2E, "wait_for", side_effect=[hello, True]), \
                    mock.patch.object(E2E, "app_database", return_value="test"), \
                    mock.patch.object(E2E, "installed_cli_version", return_value="0.5.0"), \
                    mock.patch.object(E2E, "git_head", return_value="test"), \
                    mock.patch.object(E2E, "run_entry", return_value=result) as run_entry:
                self.assertEqual(E2E.run(args), 0)
            run_entry.assert_called_once()
            self.assertEqual(run_entry.call_args[0][1]["name"], "setup-start")

    def test_android_420s_home_steps_are_gated_on_the_host_features(self):
        """The real android-420 suite: a host without both system transitions (every pinned host today) skips the
        money-home recipe with a plain line instead of dying unsupported_op inside it."""
        suite = E2E.load_suite(str(ROOT / "agent-recipes" / "e2e" / "android-420.json"))
        entry = next(r for r in suite["recipes"] if r["name"] == "money-home")
        base = {"features": [], "allow_send": False, "env": {}, "cli_version": "0.4.1"}
        context = {**base, "target": "android", "form_factor": "phone"}
        file, note, status = E2E.plan_entry(entry, suite, context)
        self.assertEqual((file, status), (None, "needs"))
        self.assertIn("system.background", note)
        self.assertIn("system.foreground", note)
        file, note, status = E2E.plan_entry(entry, suite, {**context, "features": ["system.background"]})
        self.assertEqual((file, status), (None, "needs"))
        self.assertIn("system.foreground", note)
        # A host listing both transition features runs it.
        file, note, status = E2E.plan_entry(entry, suite, {
            **context, "features": ["system.background", "system.foreground"]})
        self.assertEqual((file, status), ("android-420-money-home.json", None))


class SnapshotTests(unittest.TestCase):
    def test_every_node_of_a_real_snapshot_is_walked(self):
        nodes = list(E2E.tree_nodes(snapshot("snapshot-macos-1601c.json")))
        self.assertEqual(len(nodes), 109)
        self.assertEqual(nodes[0]["id"], "tb-sidebar")

    def test_resolve_picks_by_role_name_and_id_pattern(self):
        tree = snapshot("snapshot-macos-1601c.json")
        self.assertEqual(E2E.resolve({"role": ["textbox", "textfield"], "name": "Total amount of compensation"}, tree),
                         "fp-frm1601c:txtTax14")
        self.assertEqual(E2E.resolve({"id_regex": r"^fp-(queue)$", "group": 1}, tree), "queue")
        self.assertIsNone(E2E.resolve({"role": "textbox", "name": "Total amount of compensation"}, tree))
        phone = snapshot("snapshot-phone-2551q.json")
        self.assertEqual(E2E.resolve({"id_regex": "^(fp-table-.+)-add$", "group": 1}, phone),
                         "fp-table-frm2551Qv2018:txtSched1Atc1")
        self.assertEqual(E2E.resolve({"id": "system-keyboard", "role": "keyboard"}, phone), "system-keyboard")


class ReportTests(unittest.TestCase):
    def test_the_failing_step_and_its_wants_line(self):
        receipt = {"ok": False, "steps": [{"id": "s1", "ok": True}, {"id": "s2", "ok": False, "error": "occluded_by: x",
                                                                    "error_code": "occluded"}]}
        self.assertEqual(E2E.failing_step(receipt), ("s2", "occluded_by: x", "occluded"))
        self.assertEqual(E2E.failing_step({"ok": False, "error": "connect_failed", "error_code": "connect_failed"}),
                         (None, "connect_failed", "connect_failed"))
        with tempfile.TemporaryDirectory() as folder:
            path = write(folder, "r.wants", "# head\nclick a\n\nclick b --screenshot\n")
            self.assertEqual(E2E.wants_line_of(path, "s2"), "click b --screenshot")
            self.assertIsNone(E2E.wants_line_of(path, "s9"))

    def test_the_run_log_never_holds_the_token(self):
        token = "f00dfeedcafe1234"
        with tempfile.TemporaryDirectory() as folder:
            log = E2E.RunLog(Path(folder) / "run.log", secrets_=[token], echo=False)
            line = log.line("launch", f"GPUI_AGENT_TOKEN={token}", f"error mentioning {token}", 12.7)
            self.assertNotIn(token, line)
            self.assertNotIn(token, (Path(folder) / "run.log").read_text(encoding="utf-8"))
            self.assertRegex(line, r"\tlaunch\t.*\t12ms$")

    def test_report_lists_each_recipe(self):
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder)
            (out / "01-a").mkdir()
            (out / "01-a" / "failure.png").write_bytes(b"png")
            E2E.write_report(out, {"suite": "smoke", "target": "ios", "features": ["press"]}, [
                {"name": "a", "status": "known gap", "ms": 5, "step": "s3", "line": "click x", "error": "e | f",
                 "known_gap": "gap 1", "screenshot": str(out / "01-a" / "failure.png")},
                {"name": "b", "status": "needs", "ms": 0, "note": "needs gpui-agent-cli 0.4.1"}])
            text = (out / "report.md").read_text(encoding="utf-8")
            self.assertIn("| 1 | a | known gap | 5 | s3 `click x` | e / f (known gap: gap 1) [screenshot](01-a/failure.png) |",
                          text)
            self.assertIn("| 2 | b | needs | 0 |  | needs gpui-agent-cli 0.4.1 |", text)
            self.assertEqual(json.loads((out / "report.json").read_text())["recipes"][1]["status"], "needs")

    def test_a_setup_that_never_runs_is_a_failure_in_the_summary_and_exit_rule(self):
        results = [{"status": "setup"}, {"status": "pass"}]
        self.assertEqual(E2E.summary(results), "1 pass, 1 setup failure")
        self.assertNotIn("setup", E2E.SUCCESS_STATUSES)

    def test_a_failure_without_a_receipt_reports_stderr_before_no_receipt(self):
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder)
            recipe = Path(write(folder, "r.wants", "invoke test.open_print_state\n"))
            log = E2E.RunLog(out / "run.log", secrets_=[], echo=False)
            context = {"target": "macos", "form_factor": "desktop", "launched": False}
            with mock.patch.object(E2E, "capture_failure_evidence"):
                shown = E2E.finish_recipe(
                    {"name": "r"}, {"name": "r"}, recipe, 2, "",
                    "error: invoke 'test.open_print_state' not in schema registry\n",
                    None, "", 0.0, context, None, log, out)
                empty = E2E.finish_recipe(
                    {"name": "r"}, {"name": "r"}, recipe, 2, "", "",
                    None, "", 0.0, context, None, log, out)
            self.assertEqual(shown["status"], "fail")
            self.assertIn("not in schema registry", shown["error"])
            self.assertEqual(empty["error"], "no receipt")


LATE_FAKE_CLI = r'''
import json, sys
from pathlib import Path
args = sys.argv[1:]
log = open(sys.argv[0] + ".calls", "a")
log.write(json.dumps(args) + "\n")
rest = args[2:]
if rest and rest[0] == "--reply-timeout-ms":
    rest = rest[2:]
op = rest[0]
if op == "snapshot":
    print(open(sys.argv[0] + ".tree").read())
elif op == "screenshot":
    open(args[args.index("--out") + 1], "wb").write(b"\x89PNG")
    print("{}")
elif op == "recipe":
    path = Path(rest[rest.index("run") + 1])
    text = path.read_text()
    if "expose-table" in text:
        Path(sys.argv[0] + ".tree").write_text(Path(sys.argv[0] + ".after").read_text())
    if path.suffix == ".json":
        steps = json.loads(text)["steps"]
        ids = [step.get("id") for step in steps]
        bodies = [json.dumps(step) for step in steps]
    else:
        lines = [line for line in text.splitlines() if line.strip() and not line.lstrip().startswith("#")]
        ids = ["s" + str(n) for n in range(1, len(lines) + 1)]
        bodies = lines
    done = []
    failure = None
    for index, (step_id, body) in enumerate(zip(ids, bodies), 1):
        if "die-before-receipt" in body:
            print(f"error: {path}: line {index}: died before receipt", file=sys.stderr)
            sys.exit(1)
        failed = "fail-here" in body
        done.append({"id": step_id, "ok": not failed, "elapsed_ms": 1})
        if failed:
            done[-1]["error"] = "no such node"
            done[-1]["error_code"] = "no_node"
            failure = done[-1]
            break
    receipt = {"v": 1, "ok": failure is None, "recipe": path.name, "steps": done,
               "fingerprint": f"fp-{path.stem}-{len(ids)}", "session_reused": True,
               "elapsed_ms": 5 + len(ids)}
    print(json.dumps(receipt))
    sys.exit(1 if failure else 0)
'''


def install_late_cli(folder, before, after):
    fake = Path(folder) / "gpui-agent-late"
    fake.write_text(f"#!{sys.executable}\n" + LATE_FAKE_CLI, encoding="utf-8")
    fake.chmod(fake.stat().st_mode | stat.S_IEXEC)
    Path(str(fake) + ".tree").write_text(json.dumps(before), encoding="utf-8")
    Path(str(fake) + ".after").write_text(json.dumps(after), encoding="utf-8")
    return fake


def cli_calls(fake):
    return [json.loads(line) for line in Path(str(fake) + ".calls").read_text().splitlines()]


def recipe_call_path(call):
    return Path(call[call.index("run") + 1])


def tree_with_table():
    return {"tree": {"nodes": [
        {"id": "root", "role": "window"},
        {"id": "fp-table-x-add", "role": "button", "name": "Add row", "visible": True},
    ]}}


EMPTY_TREE = {"tree": {"nodes": [{"id": "root", "role": "window"}]}}


FAKE_CLI = r'''
import json, sys
args = sys.argv[1:]
log = open(sys.argv[0] + ".calls", "a")
log.write(json.dumps(args) + "\n")
rest = args[2:]
if rest and rest[0] == "--reply-timeout-ms":
    rest = rest[2:]
op = rest[0]
if op == "snapshot":
    print(open(sys.argv[0] + ".tree").read())
elif op == "screenshot":
    open(args[args.index("--out") + 1], "wb").write(b"\x89PNG")
    print("{}")
elif op == "recipe":
    receipt = {"v": 1, "ok": False, "recipe": "r", "steps": [
        {"id": "s1", "ok": True, "elapsed_ms": 3},
        {"id": "s2", "ok": False, "elapsed_ms": 4, "error": "occluded_by: software keyboard (a press on x)",
         "error_code": "host_error"}]}
    print(json.dumps(receipt))
    sys.exit(1)
'''


@unittest.skipUnless(os.name == "posix", "the stand-in CLI is a POSIX script")
class RunEntryTests(unittest.TestCase):
    def test_live_validation_reads_the_file_plan_entry_selected(self):
        # The primary needs a feature this host lacks, so plan_entry takes the fallback: the live validation must
        # read the fallback's steps, never the primary's. The fallback here presses a send control the entry does
        # not mark, so the run is refused; validating the primary instead would let it run.
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            write(folder, "clean.json", json.dumps({"name": "c", "steps": [
                {"id": "a", "op": "wait", "target": "fp-home"}]}))
            write(folder, "plain.wants", "click fp-queue\n")
            entry = {"name": "m", "phone": "clean.json", "needs_feature": {"phone": "software_keyboard"},
                     "fallback": "plain.wants"}
            suite = suite_of(folder, [entry])
            out = folder / "out"
            out.mkdir()
            log = E2E.RunLog(out / "run.log", echo=False)
            context = {"target": "android", "form_factor": "phone", "features": [], "cli_version": "0.4.1",
                       "allow_send": False, "env": {}}
            result = E2E.run_entry(1, entry, suite, context, None, log, out)
            self.assertEqual(result["status"], "refused")
            self.assertEqual(result["evidence_folder"], "01-m")
            self.assertIn("plain.wants", result["error"])

    def test_a_failed_recipe_reports_its_step_screenshot_and_tree(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            fake = folder / "gpui-agent"
            fake.write_text(f"#!{sys.executable}\n" + FAKE_CLI, encoding="utf-8")
            fake.chmod(fake.stat().st_mode | stat.S_IEXEC)
            Path(str(fake) + ".tree").write_text((FIXTURES / "snapshot-phone-2551q.json").read_text())
            write(folder, "delete.wants", "click $table-add\nclick $table-delete\n")
            suite = suite_of(folder, [{"name": "delete-row", "file": "delete.wants",
                                       "resolve": {"table": {"id_regex": "^(fp-table-.+)-add$", "group": 1}},
                                       "known_gap": {"phone": "gap 1"}}])
            out = folder / "out"
            log = E2E.RunLog(out / "run.log", secrets_=["tok"], echo=False)
            out.mkdir()
            agent = E2E.Agent(str(fake), "127.0.0.1:1", dict(os.environ), log)
            context = {"target": "android", "form_factor": "phone", "features": ["software_keyboard"],
                       "cli_version": "0.4.1", "allow_send": False, "env": {}}
            result = E2E.run_entry(1, suite["recipes"][0], suite, context, agent, log, out)
            self.assertEqual(result["status"], "known gap")
            self.assertEqual(result["step"], "s2")
            self.assertEqual(result["line"], "click $table-delete")
            self.assertIn("software keyboard", result["error"])
            self.assertTrue(Path(result["screenshot"]).exists())
            self.assertTrue(Path(result["tree"]).exists())
            calls = [json.loads(line) for line in Path(str(fake) + ".calls").read_text().splitlines()]
            run = next(call for call in calls if "recipe" in call)
            self.assertIn("table=fp-table-frm2551Qv2018:txtSched1Atc1", run)
            self.assertIn("--screenshot-flagged", run)
            self.assertIn("resolve\t$table\tfp-table-frm2551Qv2018:txtSched1Atc1", "\n".join(log.lines))

    def run_late_entry(self, folder, fake, entry, recipe_text):
        write(folder, entry["file"], recipe_text)
        suite = suite_of(folder, [entry])
        out = folder / "out"
        out.mkdir()
        log = E2E.RunLog(out / "run.log", secrets_=["tok"], echo=False)
        agent = E2E.Agent(str(fake), "127.0.0.1:1", dict(os.environ), log)
        context = {"target": "macos", "form_factor": "desktop", "features": [], "cli_version": "0.4.1",
                   "allow_send": False, "env": {}}
        return E2E.run_entry(1, entry, suite, context, agent, log, out), suite, out, log

    def late_entry(self, after="s1", name="late", file="late.wants"):
        spec = {"id_regex": "^(fp-table-.+)-add$", "group": 1}
        if after:
            spec["after"] = after
        return {"name": name, "file": file, "resolve": {"table": spec}}

    def test_late_resolve_finds_the_node_only_after_the_step(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            fake = install_late_cli(folder, EMPTY_TREE, tree_with_table())
            entry = self.late_entry()
            result, suite, out, log = self.run_late_entry(folder, fake, entry,
                                                          "click expose-table\nclick $table-add\n")
            self.assertEqual(E2E.check_suite(suite), [])
            self.assertEqual(result["status"], "pass")
            calls = cli_calls(fake)
            self.assertEqual([call[2] for call in calls], ["recipe", "snapshot", "recipe"])
            recipes = [call for call in calls if call[2] == "recipe"]
            first, second = recipe_call_path(recipes[0]), recipe_call_path(recipes[1])
            self.assertTrue(first.is_relative_to(out))
            self.assertTrue(second.is_relative_to(out))
            self.assertEqual(first.read_text(), "click expose-table\n")
            self.assertEqual(second.read_text(), "click $table-add\n")
            self.assertIn("table=fp-table-x", recipes[1])

    def test_resolve_without_after_still_resolves_before_one_unsplit_run(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            fake = install_late_cli(folder, tree_with_table(), tree_with_table())
            entry = self.late_entry(after=None)
            result, suite, out, log = self.run_late_entry(folder, fake, entry, "click $table-add\n")
            self.assertEqual(result["status"], "pass")
            calls = cli_calls(fake)
            self.assertEqual([call[2] for call in calls], ["snapshot", "recipe"])
            recipes = [call for call in calls if call[2] == "recipe"]
            self.assertEqual(str(recipe_call_path(recipes[0])), str((folder / "late.wants").resolve()))
            self.assertIn("table=fp-table-x", recipes[0])

    def test_a_resolve_the_variant_never_uses_is_not_resolved(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            fake = install_late_cli(folder, EMPTY_TREE, EMPTY_TREE)
            entry = self.late_entry(after=None)
            result, suite, out, log = self.run_late_entry(folder, fake, entry, "click expose-table\n")
            self.assertEqual(result["status"], "pass")
            self.assertEqual([call[2] for call in cli_calls(fake)], ["recipe"])

    def test_nothing_found_after_the_step_is_setup_with_evidence(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            fake = install_late_cli(folder, EMPTY_TREE, EMPTY_TREE)
            entry = self.late_entry()
            result, suite, out, log = self.run_late_entry(folder, fake, entry,
                                                          "click expose-table\nclick $table-add\n")
            self.assertEqual(result["status"], "setup")
            self.assertEqual(result["step"], "s1")
            self.assertIn("$table", result["error"])
            self.assertIn("after s1", result["error"])
            self.assertIn("no node matches", result["error"])
            self.assertTrue(Path(result["screenshot"]).exists())
            self.assertTrue(Path(result["tree"]).exists())
            calls = cli_calls(fake)
            self.assertEqual([call[2] for call in calls].count("recipe"), 1)

    def test_a_json_recipe_splits_at_the_named_step(self):
        recipe = {"v": 1, "name": "late-json", "app": "bir-shell", "params": ["table"], "steps": [
            {"id": "expand", "op": "click", "target": "expose-table"},
            {"id": "add", "op": "click", "target": "$table-add"},
        ]}
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            fake = install_late_cli(folder, EMPTY_TREE, tree_with_table())
            entry = self.late_entry(after="expand", name="json-late", file="late.json")
            result, suite, out, log = self.run_late_entry(folder, fake, entry, json.dumps(recipe))
            self.assertEqual(result["status"], "pass")
            calls = cli_calls(fake)
            self.assertEqual([call[2] for call in calls], ["recipe", "snapshot", "recipe"])
            recipes = [call for call in calls if call[2] == "recipe"]
            first, second = recipe_call_path(recipes[0]), recipe_call_path(recipes[1])
            self.assertEqual([step["id"] for step in json.loads(first.read_text())["steps"]], ["expand"])
            self.assertEqual([step["id"] for step in json.loads(second.read_text())["steps"]], ["add"])
            self.assertIn("table=fp-table-x", recipes[1])
            receipt = json.loads((out / "01-json-late" / "receipt.json").read_text())
            self.assertEqual([step["id"] for step in receipt["steps"]], ["expand", "add"])

    def test_a_split_wants_receipt_and_report_keep_the_original_step_ids(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            fake = install_late_cli(folder, EMPTY_TREE, tree_with_table())
            entry = self.late_entry(name="report-ids")
            result, suite, out, log = self.run_late_entry(
                folder, fake, entry, "click expose-table\nclick $table-add\nclick fail-here\n")
            self.assertEqual(result["status"], "fail")
            self.assertEqual(result["step"], "s3")
            self.assertEqual(result["line"], "click fail-here")
            receipt = json.loads((out / "01-report-ids" / "receipt.json").read_text())
            self.assertEqual([step["id"] for step in receipt["steps"]], ["s1", "s2", "s3"])

    def test_a_merged_split_receipt_lists_fingerprints_sums_elapsed_and_marks_split(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            fake = install_late_cli(folder, EMPTY_TREE, tree_with_table())
            entry = self.late_entry(name="merged-receipt")
            result, suite, out, log = self.run_late_entry(
                folder, fake, entry, "click expose-table\nclick $table-add\nclick done\n")
            self.assertEqual(result["status"], "pass")
            receipt = json.loads((out / "01-merged-receipt" / "receipt.json").read_text())
            self.assertEqual(receipt["fingerprints"], ["fp-slice-1-1", "fp-slice-2-2"])
            self.assertEqual(receipt["fingerprint"], "fp-slice-2-2")
            self.assertEqual(receipt["elapsed_ms"], 13)
            self.assertIs(receipt["split"], True)
            self.assertIn("session_reused", receipt)

    def test_a_slice_that_dies_before_its_receipt_reports_the_original_step_and_file(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            fake = install_late_cli(folder, EMPTY_TREE, tree_with_table())
            entry = self.late_entry(name="lost-receipt")
            result, suite, out, log = self.run_late_entry(
                folder, fake, entry, "click expose-table\nclick $table-add\nclick die-before-receipt\n")
            self.assertEqual(result["status"], "fail")
            self.assertEqual(result["step"], "s3")
            self.assertEqual(result["line"], "click die-before-receipt")
            self.assertIn("late.wants", result["error"])
            self.assertIn("step s3", result["error"])
            self.assertNotIn("slice-2.wants", result["error"])
            self.assertNotIn("line 2", result["error"])


class TestAccountsTestMode(unittest.TestCase):
    def test_launch_env_refuses_missing_code_bypass_and_live_send(self):
        base = {"EBIR_TEST_ENV": "1", "BIR_SFTP_DRY_RUN": "1"}
        with self.assertRaisesRegex(E2E.SuiteError, "VERIFICATION_CODE"):
            E2E.launch_env(base, "token", "addr", accounts="test")
        with self.assertRaisesRegex(E2E.SuiteError, "BIR_AUTH_BYPASS"):
            E2E.launch_env({**base, "VERIFICATION_CODE": "123456", "BIR_AUTH_BYPASS": "1"}, "token", "addr",
                           accounts="test")
        with self.assertRaisesRegex(E2E.SuiteError, "BIR_SFTP_LIVE"):
            E2E.launch_env({**base, "VERIFICATION_CODE": "123456", "BIR_SFTP_LIVE": "1"}, "token", "addr",
                           accounts="test")

    def test_test_mode_refuses_allow_send_before_launch(self):
        with self.assertRaisesRegex(E2E.SuiteError, "--accounts test refuses --allow-send"):
            E2E.parse_args(["macos", "smoke", "--accounts", "test", "--allow-send"])

    def test_android_test_mode_is_accepted_but_never_allows_send(self):
        args = E2E.parse_args(["android", "smoke", "--accounts", "test"])
        self.assertEqual((args.target, args.accounts), ("android", "test"))
        with self.assertRaisesRegex(E2E.SuiteError, "--accounts test refuses --allow-send"):
            E2E.parse_args(["android", "smoke", "--accounts", "test", "--allow-send"])

    def test_test_account_sign_in_builds_no_adb_or_command_line_secret_argv(self):
        calls = []

        def run(command, **kwargs):
            calls.append((list(map(str, command)), kwargs.get("input")))
            return SimpleNamespace(returncode=0, stdout="{}", stderr="")

        log = E2E.RunLog(secrets_=["135790", E2E.TEST_ACCOUNT_DEVICE_PIN], echo=False)
        agent = E2E.Agent("gpui-agent", "127.0.0.1:17421", {}, log)
        with mock.patch.object(E2E, "run_child", side_effect=run):
            result = E2E.sign_in_test_account(agent, "135790", log)
        self.assertEqual(result["status"], "pass")
        self.assertGreater(len(calls), 0)
        flattened = []
        for command, _input_text in calls:
            flattened.extend(command)
            self.assertEqual(Path(command[0]).name, "gpui-agent")
            self.assertNotIn(Path(command[0]).name, ("adb", "adb.exe"))
        argv_text = "\n".join(flattened)
        self.assertNotIn("135790", argv_text)
        self.assertNotIn(E2E.TEST_ACCOUNT_DEVICE_PIN, argv_text)
        self.assertEqual(sum(input_text == "135790" for _command, input_text in calls), 1)
        self.assertEqual(sum(input_text == E2E.TEST_ACCOUNT_DEVICE_PIN for _command, input_text in calls), 2)

    def test_launch_env_uses_production_account_urls_without_passing_the_code_to_the_app(self):
        with tempfile.TemporaryDirectory() as device:
            marker = Path(device) / "marker"
            marker.write_text("runner-token\n", encoding="utf-8")
            env = E2E.launch_env({"VERIFICATION_CODE": "123456", "BUWIZ_SERVER_URL": "http://127.0.0.1:3008"},
                                 "token", "addr", accounts="test", device_dir=device,
                                 database_path=str(Path(device) / "db"), test_marker=(marker, "runner-token"), test_run_dir=device)
        self.assertEqual(env["BIR_AUTH_BYPASS"], "0")
        self.assertEqual(env["BUWIZ_SERVER_URL"], "https://api.buwiz.com")
        self.assertEqual(env["BUWIZ_ACCOUNT_URL"], "https://account.buwiz.com")
        self.assertNotIn("VERIFICATION_CODE", env)
        self.assertNotIn("E2E_MOCK_ACCOUNT_URL", env)
        self.assertEqual(env["BIR_SFTP_DRY_RUN"], "1")
        self.assertNotIn("BIR_SFTP_LIVE", env)

    def test_the_test_mode_api_host_cannot_select_a_relay_or_filing_route(self):
        with tempfile.TemporaryDirectory() as folder:
            marker = Path(folder) / "marker"
            marker.write_text("runner-token\n", encoding="utf-8")
            base = {"VERIFICATION_CODE": "123456", "BUWIZ_RELAY_SEND": "1", "BIR_SFTP_PASSWORD": "secret",
                    "BIR_SFTP_LIVE": "0"}
            env = E2E.launch_env(base, "token", "addr", accounts="test", device_dir=folder,
                                 database_path=str(Path(folder) / "db"), test_marker=(marker, "runner-token"), test_run_dir=folder)
            self.assertEqual(env["BUWIZ_SERVER_URL"], "https://api.buwiz.com")
            self.assertTrue(E2E.send_env_ok(env))
            self.assertEqual((env["EBIR_TEST_ENV"], env["BIR_SFTP_DRY_RUN"]), ("1", "1"))
            for name in E2E.LIVE_SEND_VARS:
                self.assertNotIn(name, env)
            for host in ("BIR_RELAY_URL", "BIR_SFTP_HOST"):
                with self.assertRaisesRegex(E2E.SuiteError, host):
                    E2E.launch_env({**base, host: "relay.example"}, "token", "addr", accounts="test", device_dir=folder,
                                   database_path=str(Path(folder) / "db"), test_marker=(marker, "runner-token"),
                                   test_run_dir=folder)

    def test_the_test_account_marker_is_random_in_the_run_folder_and_reaches_the_launcher(self):
        with tempfile.TemporaryDirectory() as folder:
            first = E2E.write_test_runner_marker(folder)
            self.assertEqual(first[0].read_text(encoding="utf-8").strip(), first[1])
            second = E2E.write_test_runner_marker(folder)
            self.assertNotEqual(first[1], second[1])
            self.assertEqual(first[0].parent, Path(folder).resolve())
            self.assertEqual(first[0].read_text(encoding="utf-8").strip(), second[1])
            env = E2E.launch_env({"VERIFICATION_CODE": "123456"}, "token", "addr", accounts="test",
                                 device_dir=folder, database_path=str(Path(folder) / "db"), test_marker=first, test_run_dir=folder)
            self.assertEqual(env[E2E.TEST_RUN_DIR_ENV], str(Path(folder).resolve()))
            self.assertEqual(env[E2E.TEST_RUNNER_FILE_ENV], str(first[0]))
            self.assertEqual(env[E2E.TEST_RUNNER_TOKEN_ENV], first[1])
            self.assertNotIn("E2E_ACCOUNTS_TEST_RUNNER", env)

    def test_a_dotenv_cannot_supply_the_test_account_marker(self):
        script = ROOT / "scripts" / "e2e-test-account-marker.sh"
        bash = script_bash()
        self.assertIsNotNone(bash, "on Windows only Git Bash can run this check; WSL bash cannot see the checkout")
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            run = folder / "run"
            run.mkdir()
            marker = run / "marker"
            marker.write_bytes(b"token\r\n")
            env = clean_env(E2E_ACCOUNTS_TEST_RUN_DIR=str(run), E2E_ACCOUNTS_TEST_RUNNER_FILE=str(marker),
                            E2E_ACCOUNTS_TEST_RUNNER_TOKEN="token")
            good = subprocess.run([bash, str(script)], cwd=folder, env=env, capture_output=True, text=True)
            self.assertEqual(good.returncode, 0, good.stderr)
            (folder / ".env").write_text("E2E_ACCOUNTS_TEST_RUN_DIR=run\n"
                                         "E2E_ACCOUNTS_TEST_RUNNER_FILE=marker\n"
                                         "E2E_ACCOUNTS_TEST_RUNNER_TOKEN=token\n", encoding="utf-8")
            bad = subprocess.run([bash, str(script)], cwd=folder, env=env, capture_output=True, text=True)
            self.assertNotEqual(bad.returncode, 0)
            self.assertIn("only the e2e runner's per-run marker", bad.stderr)
            (folder / ".env").unlink()

            wrong = subprocess.run([bash, str(script)], cwd=folder,
                                   env={**env, E2E.TEST_RUNNER_TOKEN_ENV: "wrong"}, capture_output=True, text=True)
            self.assertNotEqual(wrong.returncode, 0)
            self.assertIn("does not match", wrong.stderr)
            missing = subprocess.run([bash, str(script)], cwd=folder,
                                     env={**env, E2E.TEST_RUNNER_FILE_ENV: str(run / "missing")},
                                     capture_output=True, text=True)
            self.assertNotEqual(missing.returncode, 0)
            self.assertIn("does not exist", missing.stderr)
            outside = folder / "outside-marker"
            outside.write_bytes(b"token\r\n")
            outside_run = subprocess.run([bash, str(script)], cwd=folder,
                                         env={**env, E2E.TEST_RUNNER_FILE_ENV: str(outside)},
                                         capture_output=True, text=True)
            self.assertNotEqual(outside_run.returncode, 0)
            self.assertIn("outside its run folder", outside_run.stderr)

    def test_mock_account_sign_in_uses_stdin_and_no_screenshot_or_command_line_code(self):
        calls = []

        class FakeAgent:
            def run(self, *args, timeout=600, input_text=None):
                calls.append((args, input_text))
                return 0, "{}", ""

        result = E2E.sign_in_mock_account(FakeAgent(), E2E.RunLog(echo=False))
        code = E2E.mock_account_params()["code_1"]
        self.assertEqual(result["status"], "pass")
        self.assertEqual(calls[5][1], code)
        self.assertEqual(sum(call[1] == code for call in calls), 1)
        flattened = "\n".join(" ".join(map(str, call[0])) for call in calls)
        self.assertNotIn(code, flattened)
        self.assertNotIn("--screenshot", flattened)
        self.assertIn("account-a@example.com", flattened)
        self.assertIn("--stdin", flattened)
        owner_pin = E2E.mock_account_params()["owner_pin"]
        self.assertEqual(sum(call[1] == owner_pin for call in calls), 2)
        self.assertNotIn(owner_pin, flattened)
        self.assertEqual(calls[6][0], ("wait-until", "--id", "set-pin-page", "--timeout-ms", "20000"))
        self.assertEqual(calls[7][0], ("type", "set-pin-first", "--stdin", "--no-read-back"))
        self.assertEqual(calls[8][0], ("type", "set-pin-again", "--stdin", "--no-read-back"))
        self.assertEqual(calls[9][0], ("click", "set-pin-done"))
        self.assertEqual(calls[10][0], ("wait-until", "--id", "setup-solo", "--timeout-ms", "30000"))
        self.assertIn("setup-solo", flattened)
        self.assertIn("wait-until", flattened)
        self.assertNotIn("wait_until", flattened)

    def test_test_account_sign_in_uses_stdin_and_no_screenshot_or_command_line_secret(self):
        calls = []

        class FakeAgent:
            def run(self, *args, timeout=600, input_text=None):
                calls.append((args, input_text))
                return 0, "{}", ""

        result = E2E.sign_in_test_account(FakeAgent(), "135790", E2E.RunLog(echo=False))
        self.assertEqual(result["status"], "pass")
        self.assertEqual(calls[5][1], "135790")
        self.assertEqual(sum(call[1] == "135790" for call in calls), 1)
        self.assertRegex(E2E.TEST_ACCOUNT_DEVICE_PIN, r"^\d{4}$")
        self.assertNotEqual(E2E.TEST_ACCOUNT_DEVICE_PIN, "135790")
        self.assertNotIn(E2E.TEST_ACCOUNT_DEVICE_PIN, "135790")
        self.assertEqual(sum(call[1] == E2E.TEST_ACCOUNT_DEVICE_PIN for call in calls), 2)
        flattened = "\n".join(" ".join(map(str, call[0])) for call in calls)
        self.assertNotIn("135790", flattened)
        self.assertNotIn(E2E.TEST_ACCOUNT_DEVICE_PIN, flattened)
        self.assertNotIn("--screenshot", flattened)
        self.assertIn("jane@buwiz.com", flattened)
        self.assertIn("--stdin", flattened)
        self.assertEqual(calls[1][0], ("wait-until", "--id", "gate-email", "--timeout-ms", "10000"))
        self.assertEqual(calls[4][0], ("wait-until", "--id", "gate-code-boxes", "--timeout-ms", "20000"))
        self.assertEqual(calls[6][0], ("wait-until", "--id", "set-pin-page", "--timeout-ms", "20000"))
        self.assertEqual(calls[7][0], ("type", "set-pin-first", "--stdin", "--no-read-back"))
        self.assertEqual(calls[8][0], ("type", "set-pin-again", "--stdin", "--no-read-back"))
        self.assertEqual(calls[9][0], ("click", "set-pin-done"))
        self.assertEqual(calls[10][0], ("wait-until", "--id", "setup-solo", "--timeout-ms", "30000"))
        self.assertIn("wait-until", flattened)
        self.assertNotIn("wait_until", flattened)

    def test_test_account_sign_out_uses_the_hyphenated_gpui_agent_wait(self):
        calls = []

        class FakeAgent:
            def run(self, *args, timeout=600, input_text=None):
                calls.append((args, input_text))
                return 0, "{}", ""

        self.assertTrue(E2E.sign_out_test_account(FakeAgent(), E2E.RunLog(echo=False)))
        self.assertEqual([call[0] for call in calls], [
            ("click", "account-row"),
            ("wait-until", "--id", "menu-account", "--timeout-ms", "5000"),
            ("click", "menu-account"),
            ("wait-until", "--id", "settings-nav-account", "--timeout-ms", "5000"),
            ("click", "settings-nav-account"),
            ("wait-until", "--id", "settings-account-sign-out", "--timeout-ms", "5000"),
            ("click", "settings-account-sign-out"),
            ("wait-until", "--id", "settings-sign-out-yes", "--timeout-ms", "5000"),
            ("click", "settings-sign-out-yes"),
            ("wait-until", "--id", "gate-start", "--timeout-ms", "20000"),
            ("wait-until", "--id", "locked-screen", "--timeout-ms", "5000"),
        ])
        self.assertNotIn("menu-logout", "\n".join(" ".join(map(str, call[0])) for call in calls))
        self.assertNotIn("wait_until", "\n".join(" ".join(map(str, call[0])) for call in calls))

    def test_test_account_sign_out_uses_the_narrow_path_on_linux(self):
        calls = []

        class FakeAgent:
            def run(self, *args, timeout=600, input_text=None):
                calls.append((args, input_text))
                return 0, "{}", ""

        self.assertTrue(E2E.sign_out_test_account(FakeAgent(), E2E.RunLog(echo=False), target="linux"))
        self.assertEqual([call[0] for call in calls], [
            ("click", "nb-avatar"),
            ("wait-until", "--id", "nb-menu-settings", "--timeout-ms", "5000"),
            ("click", "nb-menu-settings"),
            ("wait-until", "--id", "settings-nav-account", "--timeout-ms", "5000"),
            ("click", "settings-nav-account"),
            ("wait-until", "--id", "settings-account-sign-out", "--timeout-ms", "5000"),
            ("click", "settings-account-sign-out"),
            ("wait-until", "--id", "settings-sign-out-yes", "--timeout-ms", "5000"),
            ("click", "settings-sign-out-yes"),
            ("wait-until", "--id", "gate-start", "--timeout-ms", "20000"),
            ("wait-until", "--id", "locked-screen", "--timeout-ms", "5000"),
        ])

    def test_test_account_sign_out_tolerates_an_already_signed_out_suite_recipe(self):
        calls = []

        class FakeAgent:
            def run(self, *args, timeout=600, input_text=None):
                calls.append(args)
                if args[0] == "click":
                    return 1, "", "node not found"
                return 0, "{}", ""

        self.assertTrue(E2E.sign_out_test_account(FakeAgent(), E2E.RunLog(echo=False)))
        self.assertEqual(calls, [
            ("click", "account-row"),
            ("wait-until", "--id", "gate-start", "--timeout-ms", "1000"),
        ])

    def test_evidence_scanner_covers_report_log_receipt_and_screenshot_bytes(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            for name in ("report.md", "report.json", "run.log", "receipt.json", "shot.png"):
                (root / name).write_bytes(("safe" + name).encode())
            self.assertIsNone(E2E.evidence_file_with_secret(root, "135790"))
            (root / "shot.png").write_bytes(b"png-bytes-135790")
            self.assertEqual(E2E.evidence_file_with_secret(root, "135790"), root / "shot.png")
            (root / "run.log").write_bytes(b"log-bytes-135790")
            self.assertEqual(E2E.evidence_files_with_secret(root, "135790"), [root / "run.log", root / "shot.png"])

    def test_the_verification_code_is_masked_in_a_receipt_log_line_and_recipe_param_dump(self):
        log = E2E.RunLog(secrets_=["135790"], echo=False)
        line = log.line("recipe", "x", "failure quoted 135790", 0)
        self.assertNotIn("135790", line)
        dumped = json.dumps(E2E.redact_evidence_value({"params": {"code": "135790"}, "lines": [line]}, log))
        self.assertNotIn("135790", dumped)
        with tempfile.TemporaryDirectory() as folder:
            receipt = Path(folder) / "receipt.json"
            receipt.write_text('{"steps":[{"params":{"code":"135790"}}],"error":"135790"}', encoding="utf-8")
            E2E.redact_file(receipt, log)
            self.assertNotIn("135790", receipt.read_text(encoding="utf-8"))

    def test_test_mode_refuses_sign_in_recipes_and_another_email(self):
        context = {"launched": True, "env": {}, "accounts": "test", "target": "macos", "form_factor": "desktop", "features": []}
        self.assertEqual(E2E.plan_entry({"name": "sign-in", "sign_in": True, "file": "sign-in-mock.wants"}, {}, context)[2], "refused")
        ok = {"op": "type", "target": "gate-email", "text": "jane@buwiz.com"}
        other = {**ok, "text": "mallory@example.com"}
        self.assertIsNone(E2E.test_account_step_problem(ok, "test"))
        self.assertIn("jane@buwiz.com", E2E.test_account_step_problem(other, "test"))

    def run_fake_test_mode(self, folder, agent_cls, code="135790", run_entry=None, stop_side_effect=None,
                         env_guard_hook=None, cli_stdin=True):
        """Run the test-account mode against a stand-in window/data plane, with stdout and stderr captured."""
        folder = Path(folder)
        write(folder, "x.wants", "click x\n")
        suite = write(folder, "s.json", json.dumps({"v": 1, "recipes": [{"name": "x", "file": "x.wants"}]}))
        out = folder / "out"

        class AliveProcess:
            def poll(self):
                return None

        def default_database(target, stamp, accounts="bypass", **kwargs):
            device = (folder / "device").resolve()
            return device / "bir_data.db", device

        def launch(target, db, env, launch_out, log, just):
            Path(env["BIR_DEVICE_DIR"]).mkdir(parents=True, exist_ok=True)
            return AliveProcess()

        patches = [
            mock.patch.dict(os.environ, clean_env(VERIFICATION_CODE=code), clear=True),
            mock.patch.object(E2E, "check_suite", return_value=[]),
            mock.patch.object(E2E, "port_answers", return_value=False),
            mock.patch.object(E2E, "default_database", side_effect=default_database),
            mock.patch.object(E2E, "launch", side_effect=launch),
            mock.patch.object(E2E, "Agent", agent_cls),
            mock.patch.object(E2E, "installed_cli_version", return_value="test"),
            mock.patch.object(E2E, "git_head", return_value="test"),
            mock.patch.object(E2E, "wait_for", return_value={"ready": True, "platform": "desktop", "features": []}),
            mock.patch.object(E2E, "wait_for_device_marker"),
            mock.patch.object(E2E, "assert_sign_in_gate"),
            mock.patch.object(E2E, "env_guard_probe", return_value=({"env_guard": {}}, "")),
            (mock.patch.object(E2E, "env_guard_problems", side_effect=env_guard_hook) if env_guard_hook is not None else
             mock.patch.object(E2E, "env_guard_problems", return_value=[])),
            mock.patch.object(E2E, "mock_layout_is_proven", return_value=True),
            (mock.patch.object(E2E, "run_entry", side_effect=run_entry) if run_entry is not None else
             mock.patch.object(E2E, "run_entry", return_value={"name": "x", "status": "pass", "ms": 0})),
            (mock.patch.object(E2E, "stop", side_effect=stop_side_effect) if stop_side_effect is not None else
             mock.patch.object(E2E, "stop")), mock.patch.object(E2E, "close_device"),
            mock.patch.object(E2E, "cli_supports_type_stdin", return_value=cli_stdin),
        ]
        with contextlib.ExitStack() as stack:
            for patch in patches:
                stack.enter_context(patch)
            stdout, stderr = io.StringIO(), io.StringIO()
            with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
                status = E2E.main(["macos", str(suite), "--accounts", "test", "--out", str(out)])
        return status, out, stdout.getvalue(), stderr.getvalue()

    def test_a_test_account_cleanup_sign_out_failure_fails_the_run_loudly(self):
        class FakeAgent:
            def __init__(self, *args, **kwargs):
                self.calls = 0

            def run(self, *args, timeout=600, input_text=None):
                self.calls += 1
                if self.calls <= 11:
                    return 0, "{}", ""
                return 1, "", "missing"

        with tempfile.TemporaryDirectory() as folder:
            status, out, stdout, stderr = self.run_fake_test_mode(folder, FakeAgent)
            self.assertEqual(status, 1)
            self.assertIn("account may still be signed in", stdout + stderr)
            report = json.loads((out / "report.json").read_text(encoding="utf-8"))
            row = next(item for item in report["recipes"] if item["name"] == "test-account-sign-out")
            self.assertEqual(row["status"], "fail")
            self.assertIn("account may still be signed in", row["note"])

    def test_a_signed_in_timeout_leaves_no_code_in_report_files_or_output(self):
        calls = []

        class FakeAgent:
            def __init__(self, *args, **kwargs):
                pass

            def run(self, *args, timeout=600, input_text=None):
                calls.append(args)
                if len(calls) == 11:
                    return 1, "", "gate-code-boxes contain 135790"
                return 0, "{}", ""

        with tempfile.TemporaryDirectory() as folder:
            status, out, stdout, stderr = self.run_fake_test_mode(folder, FakeAgent)
            self.assertEqual(status, 2)
            self.assertNotIn("135790", stdout)
            self.assertNotIn("135790", stderr)
            self.assertIn("signed in", stderr)
            report = json.loads((out / "report.json").read_text(encoding="utf-8"))
            self.assertNotIn("135790", json.dumps(report))
            for path in out.rglob("*"):
                if path.is_file():
                    self.assertNotIn(b"135790", path.read_bytes(), str(path))
            self.assertIn(("click", "account-row"), calls, "a half-finished sign-in is signed out")

    def test_a_code_step_failure_leaves_no_code_in_report_files_or_output(self):
        calls = []

        class FakeAgent:
            def __init__(self, *args, **kwargs):
                pass

            def run(self, *args, timeout=600, input_text=None):
                calls.append(args)
                if len(calls) == 6:
                    return 1, "", "the typed code was 135790"
                return 0, "{}", ""

        with tempfile.TemporaryDirectory() as folder:
            status, out, stdout, stderr = self.run_fake_test_mode(folder, FakeAgent)
            self.assertEqual(status, 2)
            self.assertNotIn("135790", stdout + stderr)
            self.assertIn("sign-in failed at code", stderr)
            for path in out.rglob("*"):
                if path.is_file():
                    self.assertNotIn(b"135790", path.read_bytes(), str(path))
            self.assertIn(("click", "account-row"), calls, "the armed half-finished sign-in is signed out")

    def test_a_later_recipe_failure_and_step_file_leave_no_code_anywhere(self):
        class FakeAgent:
            def __init__(self, *args, **kwargs):
                pass

            def run(self, *args, timeout=600, input_text=None):
                return 0, "{}", ""

        def run_entry(index, entry, suite, context, agent, log, out):
            steps = Path(out) / "x-steps.json"
            steps.write_text("step s1 quoted 135790", encoding="utf-8")
            return {"name": entry["name"], "status": "fail", "ms": 0, "step": "s1",
                    "error": "step s1 quoted 135790"}

        with tempfile.TemporaryDirectory() as folder:
            status, out, stdout, stderr = self.run_fake_test_mode(folder, FakeAgent, run_entry=run_entry)
            self.assertEqual(status, 2)
            self.assertNotIn("135790", stdout + stderr)
            self.assertIn("evidence file contains the verification code", stderr)
            self.assertIn("deleted", stderr)
            report = json.loads((out / "report.json").read_text(encoding="utf-8"))
            self.assertNotIn("135790", json.dumps(report))
            self.assertFalse((out / "x-steps.json").exists(), "the leaking step file is deleted")
            for path in out.rglob("*"):
                if path.is_file():
                    self.assertNotIn(b"135790", path.read_bytes(), str(path))

    def test_the_evidence_scan_reports_while_the_sign_in_failure_is_propagating(self):
        class FakeAgent:
            def __init__(self, *args, **kwargs):
                pass

            def run(self, *args, timeout=600, input_text=None):
                if getattr(self, "calls", 0) == 10:
                    return 1, "", "signed-in timeout"
                self.calls = getattr(self, "calls", 0) + 1
                return 0, "{}", ""

        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder) / "out"
            out.mkdir()
            leaking = out / "seeded.log"
            leaking.write_text("135790", encoding="utf-8")
            status, out, stdout, stderr = self.run_fake_test_mode(folder, FakeAgent)
            self.assertEqual(status, 2)
            self.assertIn("sign-in failed", stderr)
            self.assertIn("evidence file contains the verification code", stderr)
            self.assertIn("deleted", stderr)
            self.assertFalse(leaking.exists())
            self.assertFalse((out / ".e2e-accounts-test-runner").exists())
            self.assertNotIn("135790", stdout + stderr)

    def test_the_evidence_scan_still_runs_when_writing_the_report_fails(self):
        class FakeAgent:
            def __init__(self, *args, **kwargs):
                pass

            def run(self, *args, timeout=600, input_text=None):
                return 0, "{}", ""

        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder) / "out"
            out.mkdir()
            leaking = out / "seeded.log"
            leaking.write_text("135790", encoding="utf-8")
            with mock.patch.object(E2E, "write_report", side_effect=E2E.SuiteError("report boom")):
                status, out, stdout, stderr = self.run_fake_test_mode(folder, FakeAgent)
            self.assertEqual(status, 2)
            self.assertIn("report boom", stderr)
            self.assertIn("evidence file contains the verification code", stderr)
            self.assertIn("deleted", stderr)
            self.assertFalse(leaking.exists())
            self.assertFalse((out / ".e2e-accounts-test-runner").exists())
            self.assertNotIn("135790", stdout + stderr)

    def test_the_evidence_scan_fails_a_run_when_a_written_file_has_the_code(self):
        class FakeAgent:
            def __init__(self, *args, **kwargs):
                pass

            def run(self, *args, timeout=600, input_text=None):
                return 0, "{}", ""

        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder) / "out"
            out.mkdir()
            (out / "seeded.log").write_text("135790", encoding="utf-8")
            status, out, stdout, stderr = self.run_fake_test_mode(folder, FakeAgent)
            self.assertEqual(status, 2)
            self.assertTrue((out / "report.json").exists())
            self.assertIn("evidence file contains the verification code", stderr)
            self.assertNotIn("135790", stdout + stderr)

    def test_sign_in_failure_is_redacted_after_the_code_step(self):
        calls = []

        class FakeAgent:
            def run(self, *args, timeout=600, input_text=None):
                calls.append((args, input_text))
                if len(calls) == 11:
                    return 1, "", "gate-code-boxes contain 135790"
                return 0, "{}", ""

        log = E2E.RunLog(secrets_=["135790"], echo=False)
        with self.assertRaises(E2E.SuiteError) as raised:
            E2E.sign_in_test_account(FakeAgent(), "135790", log)
        self.assertNotIn("135790", str(raised.exception))
        self.assertIn("signed in", str(raised.exception))

    def test_the_test_sign_out_details_are_redacted_before_the_report(self):
        log = E2E.RunLog(secrets_=["135790"], echo=False)
        header = {"test_sign_out": {"status": "fail", "error": "sign-out quoted 135790"}}
        redacted = E2E.redact_evidence_value(header, log)
        self.assertNotIn("135790", json.dumps(redacted))
        self.assertIn("sign-out quoted", redacted["test_sign_out"]["error"])

    def test_the_runner_environment_has_no_verification_code_for_child_processes(self):
        seen = []

        def run(args):
            seen.append(E2E.VERIFICATION_CODE_ENV in os.environ)
            return 0

        with mock.patch.dict(os.environ, clean_env(VERIFICATION_CODE="135790"), clear=True), \
                mock.patch.object(E2E, "run", side_effect=run):
            for accounts in ("bypass", "mock", "test"):
                with self.subTest(accounts=accounts):
                    seen.clear()
                    status = E2E.main(["macos", "smoke", "--accounts", accounts])
                    self.assertEqual(status, 0)
                    self.assertEqual(seen, [False])
        child = E2E.child_env({E2E.VERIFICATION_CODE_ENV: "135790", "PATH": os.environ.get("PATH", "")})
        self.assertNotIn(E2E.VERIFICATION_CODE_ENV, child)
        self.assertIn("PATH", child)

        child_envs = []

        def capture_child(*args, **kwargs):
            child_envs.append(kwargs.get("env") or {})
            command = args[0]
            if command[:2] == ["xcrun", "simctl"]:
                stdout = json.dumps({"devices": {"os": [{"state": "Booted", "udid": "device"}]}})
            elif "--version" in command:
                stdout = "gpui-agent-cli 0.5.0\n"
            elif command[:2] == ["gpui-agent", "type"]:
                stdout = "--stdin Read the text from stdin"
            else:
                stdout = "abc1234\n"
            return SimpleNamespace(returncode=0, stdout=stdout, stderr="")

        with mock.patch.object(E2E.subprocess, "run", side_effect=capture_child), \
                mock.patch.dict(os.environ, {E2E.VERIFICATION_CODE_ENV: "135790"}, clear=False):
            E2E.installed_cli_version()
            E2E.cli_supports_type_stdin()
            E2E.git_head()
            E2E.close_device("ios", "127.0.0.1:1", {}, E2E.RunLog(echo=False))
        self.assertGreaterEqual(len(child_envs), 4)
        self.assertTrue(all(E2E.VERIFICATION_CODE_ENV not in env for env in child_envs))

    def test_a_trailing_newline_secret_is_still_masked_and_scanned(self):
        log = E2E.RunLog(secrets_=["135790\n"], echo=False)
        self.assertNotIn("135790", log.redact("the code 135790 appeared"))
        with tempfile.TemporaryDirectory() as folder:
            leaked = Path(folder) / "leak.log"
            leaked.write_text("135790", encoding="utf-8")
            self.assertEqual(E2E.evidence_files_with_secret(folder, "135790\n"), [leaked])

    def test_the_evidence_scan_finds_utf16_spellings_of_the_code(self):
        with tempfile.TemporaryDirectory() as folder:
            little = Path(folder) / "little.log"
            big = Path(folder) / "big.log"
            little.write_bytes("135790".encode("utf-16-le"))
            big.write_bytes("135790".encode("utf-16-be"))
            found = E2E.evidence_files_with_secret(folder, "135790\n")
            self.assertEqual(found, [big, little])

    def test_redaction_pending_report_and_scan_survive_a_raising_stop(self):
        class FakeAgent:
            def __init__(self, cli, addr, env, *args, **kwargs):
                self.calls = 0
                self.env = env

            def run(self, *args, timeout=600, input_text=None):
                self.calls += 1
                if self.calls == 5:
                    out = Path(self.env[E2E.TEST_RUN_DIR_ENV])
                    (out / "app.log").write_text("the code is 135790", encoding="utf-8")
                    pending = Path(self.env[E2E.PENDING_FILE_VAR])
                    pending.parent.mkdir(parents=True, exist_ok=True)
                    pending.write_text('{"request_id":"fake","secret":"fake"}', encoding="utf-8")
                    return 1, "", "the code page never opened"
                return 0, "{}", ""

        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder) / "out"
            out.mkdir()
            leaking = out / "seeded.log"
            leaking.write_text("135790", encoding="utf-8")
            status, out, stdout, stderr = self.run_fake_test_mode(folder, FakeAgent, stop_side_effect=E2E.SuiteError("stop boom"))
            self.assertEqual(status, 2)
            self.assertIn("stop boom", stderr)
            self.assertTrue((out / "app.log").exists())
            self.assertNotIn("135790", (out / "app.log").read_text(encoding="utf-8"))
            report = json.loads((out / "report.json").read_text(encoding="utf-8"))
            self.assertIn("pending, not cancelled", str(report.get("test_sign_in_pending", "")).lower())
            self.assertIn("evidence file contains the verification code", stderr)
            self.assertFalse(leaking.exists())

    def test_an_undeletable_leaking_file_is_truncated_and_fails_loudly(self):
        class FakeAgent:
            def __init__(self, *args, **kwargs):
                pass

            def run(self, *args, timeout=600, input_text=None):
                return 0, "{}", ""

        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder) / "out"
            out.mkdir()
            leaking = out / "seeded.log"
            leaking.write_text("135790", encoding="utf-8")
            original_unlink = Path.unlink

            def locked(path, *args, **kwargs):
                if path.name == leaking.name:
                    raise OSError("locked")
                return original_unlink(path, *args, **kwargs)

            with mock.patch.object(Path, "unlink", locked):
                status, out, stdout, stderr = self.run_fake_test_mode(folder, FakeAgent)
            self.assertEqual(status, 2)
            self.assertTrue(leaking.exists())
            self.assertEqual(leaking.read_bytes(), b"")
            self.assertIn("could not be deleted", stderr)
            self.assertIn("truncated", stderr)

    def test_a_pending_sign_in_before_the_code_page_is_reported_as_pending_not_cancelled(self):
        class FakeAgent:
            def __init__(self, cli, addr, env, *args, **kwargs):
                self.calls = 0
                self.pending_file = Path(env[E2E.PENDING_FILE_VAR])

            def run(self, *args, timeout=600, input_text=None):
                self.calls += 1
                if self.calls == 5:
                    self.pending_file.parent.mkdir(parents=True, exist_ok=True)
                    self.pending_file.write_text('{"request_id":"fake","secret":"fake"}', encoding="utf-8")
                    return 1, "", "the code page never opened"
                return 0, "{}", ""

        with tempfile.TemporaryDirectory() as folder:
            status, out, stdout, stderr = self.run_fake_test_mode(folder, FakeAgent)
            self.assertEqual(status, 2)
            report = json.loads((out / "report.json").read_text(encoding="utf-8"))
            self.assertIn("pending, not cancelled", str(report.get("test_sign_in_pending", "")).lower())
            self.assertNotIn("135790", json.dumps(report))
            self.assertFalse(any((Path(folder) / "device").glob("*.buwiz-pending-sign-in.json")))

    def test_env_guard_checks_the_verification_code_is_absent(self):
        class FakeAgent:
            def __init__(self, *args, **kwargs):
                pass

            def run(self, *args, timeout=600, input_text=None):
                return 0, "{}", ""

        seen = []
        def capture(info, removed):
            seen.append(tuple(removed))
            return []

        with tempfile.TemporaryDirectory() as folder:
            status, out, stdout, stderr = self.run_fake_test_mode(folder, FakeAgent, env_guard_hook=capture)
        self.assertEqual(status, 0, stderr)
        self.assertTrue(seen)
        self.assertIn(E2E.VERIFICATION_CODE_ENV, seen[0])

    def test_the_marker_is_owner_only_when_written_and_deleted_after_the_run(self):
        with tempfile.TemporaryDirectory() as folder:
            path, token = E2E.write_test_runner_marker(folder)
            if os.name != "nt":
                self.assertEqual(stat.S_IMODE(path.stat().st_mode), 0o600)
        class FakeAgent:
            def __init__(self, *args, **kwargs):
                pass

            def run(self, *args, timeout=600, input_text=None):
                return 0, "{}", ""
        with tempfile.TemporaryDirectory() as folder:
            status, out, stdout, stderr = self.run_fake_test_mode(folder, FakeAgent)
            self.assertEqual(status, 0, stderr)
            self.assertFalse((out / ".e2e-accounts-test-runner").exists())
            report = json.loads((out / "report.json").read_text(encoding="utf-8"))
            self.assertNotIn("test_device_registered", report)

    def test_an_early_launch_failure_still_deletes_the_runner_marker(self):
        class FakeAgent:
            def __init__(self, *args, **kwargs):
                pass

            def run(self, *args, timeout=600, input_text=None):
                return 0, "{}", ""

        with tempfile.TemporaryDirectory() as folder:
            with mock.patch.object(E2E, "launch_env", side_effect=E2E.SuiteError("launch boom")):
                status, out, stdout, stderr = self.run_fake_test_mode(folder, FakeAgent)
            self.assertEqual(status, 2)
            self.assertIn("launch boom", stderr)
            self.assertFalse((out / ".e2e-accounts-test-runner").exists())

    def test_a_marker_write_failure_still_deletes_the_partial_token_file(self):
        class FakeAgent:
            def __init__(self, *args, **kwargs):
                pass

            def run(self, *args, timeout=600, input_text=None):
                return 0, "{}", ""

        def broken_marker(folder):
            path = Path(folder) / ".e2e-accounts-test-runner"
            path.write_text("partial-token\n", encoding="utf-8")
            raise E2E.SuiteError("write boom")

        with tempfile.TemporaryDirectory() as folder:
            with mock.patch.object(E2E, "write_test_runner_marker", side_effect=broken_marker):
                status, out, stdout, stderr = self.run_fake_test_mode(folder, FakeAgent)
            self.assertEqual(status, 2)
            self.assertIn("write boom", stderr)
            self.assertFalse((out / ".e2e-accounts-test-runner").exists())

    def test_test_mode_refuses_a_cli_without_type_stdin_before_launching(self):
        class FakeAgent:
            def __init__(self, *args, **kwargs):
                raise AssertionError("the agent must never be opened")

        with tempfile.TemporaryDirectory() as folder:
            status, out, stdout, stderr = self.run_fake_test_mode(folder, FakeAgent, cli_stdin=False)
            self.assertEqual(status, 2)
            self.assertIn("type command supports --stdin", stderr)

    def test_the_bash_marker_script_accepts_the_file_the_runner_writes(self):
        bash = script_bash()
        self.assertIsNotNone(bash, "on Windows only Git Bash can run this check; WSL bash cannot see the checkout")
        script = ROOT / "scripts" / "e2e-test-account-marker.sh"
        with tempfile.TemporaryDirectory() as folder:
            run = Path(folder) / "run"
            run.mkdir()
            marker, token = E2E.write_test_runner_marker(run)
            self.assertEqual(marker.read_bytes(), token.encode() + b"\n")
            env = clean_env(E2E_ACCOUNTS_TEST_RUN_DIR=str(run), E2E_ACCOUNTS_TEST_RUNNER_FILE=str(marker),
                            E2E_ACCOUNTS_TEST_RUNNER_TOKEN=token)
            done = subprocess.run([bash, str(script)], cwd=folder, env=env, capture_output=True, text=True)
            self.assertEqual(done.returncode, 0, done.stderr)

    def test_the_windows_marker_compare_is_case_sensitive(self):
        recipe = Path("justfile").read_text(encoding="utf-8")
        self.assertIn(" -cne $env:E2E_ACCOUNTS_TEST_RUNNER_TOKEN", recipe)

    def test_the_test_account_docs_do_not_claim_a_devices_post(self):
        docs = (ROOT / "docs" / "proof" / "E2E.md").read_text(encoding="utf-8")
        section = docs.split("## `--accounts test`", 1)[1].split("## `--accounts mock`", 1)[0]
        self.assertNotIn("/api/devices", section)

    def test_test_mode_requires_a_gpui_agent_cli_with_type_stdin(self):
        def no_stdin(*args, **kwargs):
            return SimpleNamespace(returncode=0, stdout="Usage: gpui-agent type <TARGET> [TEXT]", stderr="")
        self.assertFalse(E2E.cli_supports_type_stdin("gpui-agent", run=no_stdin))
        def with_stdin(*args, **kwargs):
            return SimpleNamespace(returncode=0, stdout="--stdin Read the text from stdin", stderr="")
        self.assertTrue(E2E.cli_supports_type_stdin("gpui-agent", run=with_stdin))

    def test_runner_scans_evidence_after_writing_the_report(self):
        source = Path(E2E.__file__).read_text(encoding="utf-8")
        report_at = source.index("write_report(out, header, results)")
        scan_at = source.index("evidence_files_with_secret(out,", report_at)
        self.assertLess(report_at, scan_at)
        self.assertIn("evidence file contains the verification code", source)

    def test_test_mode_signout_is_armed_before_the_code_step(self):
        source = Path(E2E.__file__).read_text(encoding="utf-8")
        self.assertLess(source.index("test_signin_done = True"), source.index("sign_in_test_account(window"))

    def test_launcher_requires_the_runner_marker_and_drops_the_code(self):
        recipe = Path("justfile").read_text(encoding="utf-8")
        self.assertIn("e2e-test-account-marker.sh", recipe)
        self.assertIn("E2E_ACCOUNTS_TEST_RUN_DIR E2E_ACCOUNTS_TEST_RUNNER_FILE E2E_ACCOUNTS_TEST_RUNNER_TOKEN", recipe)
        self.assertIn("must be launched by the e2e runner", recipe)
        names = Path("scripts/test-guard-names.txt").read_text(encoding="utf-8")
        for removed in ("BIR_RELAY_URL", "BUWIZ_RELAY_SEND", "VERIFICATION_CODE"):
            self.assertIn(removed, names.split(), f"{removed} must be a guard-listed name so the launcher never passes it on")


class KeybindingResolveTests(unittest.TestCase):
    class CatalogAgent:
        def __init__(self, rows):
            self.rows = rows

        def keybindings(self):
            return self.rows

    def test_keybinding_catalog_resolves_a_listed_chord_to_its_binding_id(self):
        agent = self.CatalogAgent([
            {"id": "menu.Buwiz Forms/Hide Buwiz Forms#57", "chord": "cmd-h"},
            {"id": "menu.Buwiz Forms/Quit Buwiz Forms#56", "chord": "cmd-q"},
        ])
        value, node, why = E2E.resolve_param("quit_key", {"keybinding_chords": ["cmd-q", "ctrl-q"]}, agent,
                                             E2E.RunLog(None, echo=False))
        self.assertEqual(value, "menu.Buwiz Forms/Quit Buwiz Forms#56")
        self.assertIsNone(node)
        self.assertEqual(why, "no keybinding has chord cmd-q/ctrl-q")

    def test_keybinding_catalog_miss_names_every_requested_chord(self):
        agent = self.CatalogAgent([{"id": "menu.Buwiz Forms/Hide Buwiz Forms#57", "chord": "cmd-h"}])
        value, node, why = E2E.resolve_param("quit_key", {"keybinding_chords": ["cmd-q", "ctrl-q"]}, agent,
                                             E2E.RunLog(None, echo=False))
        self.assertIsNone(value)
        self.assertIsNone(node)
        self.assertEqual(why, "no keybinding has chord cmd-q/ctrl-q")


class RelaunchRecipeTests(unittest.TestCase):
    def write_recipe(self, folder):
        path = Path(folder) / "quit.json"
        path.write_text(json.dumps({"v": 1, "steps": [
            {"id": "quit", "op": "keybinding", "binding": "$quit_key", "scope": "global", "confirm": True},
            {"id": "again", "op": "relaunch"},
            {"id": "pin", "op": "wait_until", "target": "owner-lock-page"},
        ]}), encoding="utf-8")
        return path

    def test_relaunch_steps_are_runner_owned_json_ops(self):
        with tempfile.TemporaryDirectory() as folder:
            path = self.write_recipe(folder)
            self.assertEqual(E2E.relaunch_steps(path), [1])
            wants = Path(folder) / "quit.wants"
            wants.write_text("relaunch\n", encoding="utf-8")
            self.assertEqual(E2E.relaunch_steps(wants), [])

    def test_validation_copy_omits_relaunch_and_parts_mark_the_boundary(self):
        with tempfile.TemporaryDirectory() as folder:
            path = self.write_recipe(folder)
            filtered = E2E.without_relaunch_steps(path, Path(folder) / "filtered.json")
            self.assertEqual([step["op"] for step in json.loads(filtered.read_text())["steps"]],
                             ["keybinding", "wait_until"])
            parts = E2E.write_relaunch_parts(path, folder)
            self.assertEqual([[step["id"] for step in json.loads(part["path"].read_text())["steps"]]
                              for part in parts], [["quit"], ["pin"]])
            self.assertEqual([part["relaunch_after"] for part in parts], [True, False])

    def test_relaunch_structure_refuses_edge_and_consecutive_ops(self):
        with tempfile.TemporaryDirectory() as folder:
            for steps, expected in (
                    ([{"op": "relaunch"}, {"op": "wait"}], "no driven step before"),
                    ([{"op": "wait"}, {"op": "relaunch"}], "no driven step after"),
                    ([{"op": "wait"}, {"op": "relaunch"}, {"op": "relaunch"}, {"op": "wait"}], "consecutive")):
                path = Path(folder) / (expected.split()[0] + ".json")
                path.write_text(json.dumps({"v": 1, "steps": steps}), encoding="utf-8")
                self.assertIn(expected, "; ".join(E2E.relaunch_structure_problems(path)))

    def test_only_a_terminal_connection_close_is_the_expected_relaunch_disconnect(self):
        receipt = {"ok": False, "steps": [{"id": "quit", "ok": False, "error": "connection closed",
                                           "error_code": "no_reply"}]}
        fixed, changed = E2E.normalized_relaunch_disconnect(receipt)
        self.assertTrue(changed)
        self.assertTrue(fixed["ok"])
        self.assertEqual(fixed["steps"][0]["note"], "expected disconnect before runner relaunch")
        unchanged, changed = E2E.normalized_relaunch_disconnect(
            {"ok": False, "steps": [{"id": "x", "ok": False, "error": "no node", "error_code": "not_found"}]})
        self.assertFalse(changed)
        self.assertFalse(unchanged["ok"])



class AccountsModeEntryTests(unittest.TestCase):
    def test_an_accounts_mock_entry_is_skipped_in_bypass_and_planned_in_mock(self):
        entry = {"name": "sign-in", "file": "sign-in.wants", "accounts": "mock"}
        base = {"target": "windows", "form_factor": "desktop", "features": [], "cli_version": "0.5.0",
                "allow_send": False, "env": {}}
        self.assertEqual(E2E.plan_entry(entry, {}, {**base, "accounts": "bypass"})[2], "skipped")
        self.assertEqual(E2E.plan_entry(entry, {}, {**base, "accounts": "mock"})[:2], ("sign-in.wants", None))

    def test_the_accounts_field_names_only_known_modes(self):
        self.assertTrue(E2E.account_mode_applies({"accounts": ["mock", "test"]}, "mock"))
        self.assertFalse(E2E.account_mode_applies({"accounts": "mock"}, "bypass"))


class ExternalSystemTests(unittest.TestCase):
    def test_windows_android_and_ios_foreground_steps_are_external_until_the_host_lists_them(self):
        with tempfile.TemporaryDirectory() as folder:
            path = write(folder, "return.json", json.dumps({"v": 1, "steps": [
                {"id": "return", "op": "system", "action": "foreground"},
                {"id": "home", "op": "click", "target": "home"}
            ]}))
            for target in ("windows", "android", "ios", "macos"):
                with self.subTest(target=target):
                    context = {"target": target, "features": []}
                    self.assertEqual(E2E.external_system_positions(path, context), [0])
                    context = {"target": target, "features": ["system.foreground"]}
                    self.assertEqual(E2E.external_system_positions(path, context), [])
            self.assertEqual(E2E.external_system_positions(path, {"target": "linux", "features": []}), [])

    def test_static_check_accepts_android_foreground_because_the_runner_performs_it(self):
        with tempfile.TemporaryDirectory() as folder:
            recipe = write(folder, "return.json", json.dumps({"v": 1, "steps": [
                {"id": "return", "op": "system", "action": "foreground"},
                {"id": "home", "op": "click", "target": "home"}
            ]}))
            suite = suite_of(folder, [{"name": "return", "phone": recipe.name}])
            problems = "\n".join(E2E.check_suite(suite))
            self.assertNotIn("system.foreground", problems)

    def test_android_foreground_starts_the_existing_single_task_activity_without_force_stopping_it(self):
        calls = []

        def fake_run(command, **kwargs):
            calls.append(list(command))
            output = ""
            if "dumpsys" in command:
                output = ("topResumedActivity=ActivityRecord{u0 "
                          "dev.goldcoders.bir/com.longbridge.nsh.DevActivity t1}")
            return subprocess.CompletedProcess(command, 0, output, "")

        with mock.patch.object(E2E, "android_adb", return_value="adb"), \
                mock.patch.object(E2E, "android_serial", return_value="emulator-5554"), \
                mock.patch.object(E2E, "run_child", side_effect=fake_run), \
                mock.patch.object(E2E.time, "sleep", return_value=None):
            self.assertIsNone(E2E.android_system_foreground(FakeLog()))
        start = next(command for command in calls if "am" in command)
        self.assertIn("dev.goldcoders.bir/com.longbridge.nsh.DevActivity", start)
        self.assertNotIn("-S", start)

    def test_windows_foreground_minimizes_before_restore_and_waits_for_focus_return(self):
        class FakeUser32:
            def __init__(self):
                self.calls = []
                self.iconic = False
                self.foreground = 77

            def ShowWindow(self, hwnd, command):
                self.calls.append(("show", hwnd, command))
                if command == 11:
                    self.iconic = True
                    self.foreground = 999
                elif command == 9:
                    self.iconic = False

            def IsIconic(self, hwnd):
                return self.iconic

            def GetForegroundWindow(self):
                return self.foreground

            def SetForegroundWindow(self, hwnd):
                self.calls.append(("foreground", hwnd))
                self.foreground = hwnd
                return True

            def keybd_event(self, *args):
                self.calls.append(("key", args))

        user32 = FakeUser32()
        log = FakeLog()
        marks = []

        def return_started():
            marks.append(list(user32.calls))

        with mock.patch.object(E2E.time, "sleep", return_value=None):
            self.assertIsNone(E2E.windows_defocus_refocus(
                user32, 77, "eBIRForms", log, return_started=return_started))
        self.assertEqual(marks, [[("show", 77, 11)]])
        shows = [call for call in user32.calls if call[0] == "show"]
        self.assertEqual(shows, [("show", 77, 11), ("show", 77, 9)])
        self.assertIn(("foreground", 77), user32.calls)
        self.assertEqual([line[1] for line in log.lines], ["defocus", "foreground"])

    def test_windows_restore_gets_its_own_deadline_after_a_slow_minimize(self):
        class FakeUser32:
            def __init__(self):
                self.iconic = False
                self.foreground = 77

            def ShowWindow(self, hwnd, command):
                if command == 11:
                    self.iconic = True
                    self.foreground = 999
                elif command == 9:
                    self.iconic = False

            def IsIconic(self, hwnd):
                return self.iconic

            def GetForegroundWindow(self):
                return self.foreground

            def SetForegroundWindow(self, hwnd):
                self.foreground = hwnd
                return True

            def keybd_event(self, *args):
                pass

        with mock.patch.object(E2E.time, "sleep", return_value=None), \
                mock.patch.object(E2E.time, "monotonic", side_effect=[0, 9.9, 9.95, 10.0]):
            self.assertIsNone(E2E.windows_defocus_refocus(FakeUser32(), 77, "Buwiz Forms", FakeLog(), timeout=10))

    def test_windows_host_process_image_is_the_exe_never_the_window_title(self):
        self.assertTrue(E2E.windows_host_process_image(
            r"C:\target\debug\nsh-app-nsh-app-ebirforms-d97e3e8f-windows-host.exe"))
        self.assertFalse(E2E.windows_host_process_image(r"C:\target\debug\eBIRForms.exe"))
        self.assertFalse(E2E.windows_host_process_image(r"C:\target\debug\cargo.exe"))

    def test_windows_foreground_fails_when_the_window_never_defocuses(self):
        class NeverMinimizes:
            def __init__(self):
                self.calls = []

            def ShowWindow(self, hwnd, command):
                self.calls.append(("show", hwnd, command))

            def IsIconic(self, hwnd):
                return False

            def GetForegroundWindow(self):
                return 77

            def SetForegroundWindow(self, hwnd):
                self.calls.append(("foreground", hwnd))
                return True

            def keybd_event(self, *args):
                self.calls.append(("key", args))

        user32 = NeverMinimizes()
        with mock.patch.object(E2E.time, "sleep", return_value=None), \
                mock.patch.object(E2E.time, "monotonic", side_effect=[0, 0, 20]):
            failure = E2E.windows_defocus_refocus(user32, 77, "eBIRForms", FakeLog(), timeout=10)
        self.assertIsNotNone(failure)
        self.assertIn("did not defocus", failure)
        self.assertNotIn(("foreground", 77), user32.calls)

    def test_mock_tin_read_count_excludes_details_and_posts(self):
        with tempfile.TemporaryDirectory() as folder:
            log_path = Path(folder) / "mock-account.log"
            log_path.write_text(
                "[mock-account] GET /api/tax-profiles\n"
                "[mock-account] GET /api/tax-profiles/claim-1/details\n"
                "[mock-account] POST /api/tax-profiles\n"
                "[mock-account] GET /api/tax-profiles\n",
                encoding="utf-8")
            self.assertEqual(E2E.mock_tax_profile_reads(log_path), 2)

    def test_wait_for_mock_tin_read_polls_until_a_new_read_is_logged(self):
        with tempfile.TemporaryDirectory() as folder, \
                mock.patch.object(E2E, "mock_tax_profile_reads", side_effect=[1, 1, 2]) as reads, \
                mock.patch.object(E2E.time, "sleep", return_value=None):
            self.assertIsNone(E2E.wait_for_mock_tin_read(
                {"out": Path(folder)}, FakeLog(), 1, "windows-system"))
        self.assertEqual(reads.call_count, 3)

    def test_wait_for_mock_tin_read_times_out_without_one(self):
        with tempfile.TemporaryDirectory() as folder, \
                mock.patch.object(E2E, "mock_tax_profile_reads", return_value=1), \
                mock.patch.object(E2E.time, "sleep", return_value=None), \
                mock.patch.object(E2E.time, "monotonic", side_effect=[0, 1, 11]):
            failure = E2E.wait_for_mock_tin_read({"out": Path(folder)}, FakeLog(), 1, "windows-system", timeout=10)
        self.assertIn("did not re-read", failure)

    def test_external_foreground_waits_for_the_declared_mock_tin_read(self):
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder)
            (out / "mock-account.log").write_text("[mock-account] GET /api/tax-profiles\n", encoding="utf-8")
            context = {"target": "windows", "accounts": "mock", "out": out}
            def marked(*_args, **kwargs):
                kwargs["return_started"]()
                return None

            with mock.patch.object(E2E, "windows_system_foreground", side_effect=marked), \
                    mock.patch.object(E2E, "wait_for_mock_tin_read", return_value=None) as waited:
                self.assertIsNone(E2E.perform_external_system(
                    "foreground", context, FakeLog(), foreground_wait="tin-read"))
            waited.assert_called_once()
            self.assertEqual(waited.call_args.args[2], 1)

    def test_external_foreground_wait_ignores_a_read_started_before_the_return_began(self):
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder)
            log_path = out / "mock-account.log"
            log_path.write_text("[mock-account] GET /api/tax-profiles\n", encoding="utf-8")
            context = {"target": "windows", "accounts": "mock", "out": out}

            def before_return(*_args, **kwargs):
                with log_path.open("a", encoding="utf-8") as log:
                    log.write("[mock-account] GET /api/tax-profiles\n")
                kwargs["return_started"]()
                return None

            with mock.patch.object(E2E, "windows_system_foreground", side_effect=before_return), \
                    mock.patch.object(E2E, "wait_for_mock_tin_read", return_value=None) as waited:
                self.assertIsNone(E2E.perform_external_system(
                    "foreground", context, FakeLog(), foreground_wait="tin-read"))
            self.assertEqual(waited.call_args.args[2], 2)

    def test_external_foreground_wait_counts_a_fast_read_inside_the_foreground_poll(self):
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder)
            log_path = out / "mock-account.log"
            log_path.write_text("[mock-account] GET /api/tax-profiles\n", encoding="utf-8")
            context = {"target": "windows", "accounts": "mock", "out": out}

            def fast_read(*_args, **kwargs):
                kwargs["return_started"]()
                with log_path.open("a", encoding="utf-8") as log:
                    log.write("[mock-account] GET /api/tax-profiles\n")
                return None

            with mock.patch.object(E2E, "windows_system_foreground", side_effect=fast_read):
                self.assertIsNone(E2E.perform_external_system(
                    "foreground", context, FakeLog(), foreground_wait="tin-read"))

    def test_external_foreground_wait_is_a_mock_foreground_contract_only(self):
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder)
            (out / "mock-account.log").write_text("", encoding="utf-8")
            mock_context = {"target": "windows", "accounts": "mock", "out": out}
            failure = E2E.perform_external_system("background", mock_context, FakeLog(), foreground_wait="tin-read")
            self.assertIn("cannot use foreground_wait", failure)
            bypass_context = {"target": "windows", "accounts": "bypass", "out": out}
            failure = E2E.perform_external_system("foreground", bypass_context, FakeLog(), foreground_wait="tin-read")
            self.assertIn("needs the loopback mock account server", failure)

    def test_static_check_accepts_macos_foreground_because_the_runner_performs_it(self):
        with tempfile.TemporaryDirectory() as folder:
            returning = write(folder, "return.json", json.dumps({"v": 1, "steps": [
                {"id": "return", "op": "system", "action": "foreground"},
                {"id": "home", "op": "click", "target": "home"}
            ]}))
            staying = write(folder, "stay.json", json.dumps({"v": 1, "steps": [
                {"id": "home", "op": "click", "target": "home"}
            ]}))
            suite = suite_of(folder, [{"name": "return", "desktop": returning.name, "linux": staying.name}])
            problems = "\n".join(E2E.check_suite(suite))
            self.assertNotIn("system.foreground", problems)
            linux_also_returns = suite_of(folder, [{"name": "return", "desktop": returning.name}])
            problems = "\n".join(E2E.check_suite(linux_also_returns))
            self.assertIn("linux", problems, "a foreground step in the file linux runs must still fail")

    def test_macos_foreground_activates_the_one_host_process_by_its_unix_id(self):
        calls = []
        frontmost = {"value": False}

        def fake_run(command, **kwargs):
            calls.append(list(command))
            if command[:2] == ["ps", "-axo"]:
                return subprocess.CompletedProcess(command, 0, "4242 /Users/x/target/debug/nsh-app-y-macos-host\n", "")
            script = command[-1]
            if script.startswith('tell application "System Events" to set frontmost'):
                frontmost["value"] = True
                return subprocess.CompletedProcess(command, 0, "", "")
            return subprocess.CompletedProcess(command, 0, "true" if frontmost["value"] else "false", "")

        with mock.patch.object(E2E.sys, "platform", "darwin"), \
                mock.patch.object(E2E, "run_child", side_effect=fake_run), \
                mock.patch.object(E2E.time, "sleep", return_value=None):
            self.assertIsNone(E2E.macos_system_foreground(FakeLog()))
        activations = [call[-1] for call in calls if call[0] == "/usr/bin/osascript"
                       and "set frontmost" in call[-1]]
        self.assertTrue(activations, "System Events was never asked to foreground the process")
        for script in activations:
            self.assertIn("unix id is 4242", script)
        checks = [call[-1] for call in calls if call[0] == "/usr/bin/osascript" and "AXMain" in call[-1]]
        self.assertTrue(checks, "the key window was never verified")
        for script in checks:
            self.assertIn("frontmost of p", script)
            self.assertIn('attribute "AXMain"', script)

    def test_macos_foreground_defocuses_an_already_frontmost_host_before_activating_it(self):
        calls = []
        state = {"frontmost": True, "key": False}

        def fake_run(command, **kwargs):
            calls.append(list(command))
            if command[:2] == ["ps", "-axo"]:
                return subprocess.CompletedProcess(command, 0, "4242 /Users/x/target/debug/nsh-app-y-macos-host\n", "")
            script = command[-1]
            if 'name is "Finder"' in script:
                state["frontmost"] = False
                state["key"] = False
                return subprocess.CompletedProcess(command, 0, "", "")
            if "set frontmost" in script and "unix id is 4242" in script:
                state["frontmost"] = True
                state["key"] = True
                return subprocess.CompletedProcess(command, 0, "", "")
            if "return frontmost of p" in script:
                return subprocess.CompletedProcess(command, 0, "true" if state["frontmost"] else "false", "")
            return subprocess.CompletedProcess(
                command, 0, "true" if state["frontmost"] and state["key"] else "false", "")

        log = FakeLog()
        with mock.patch.object(E2E.sys, "platform", "darwin"), \
                mock.patch.object(E2E, "run_child", side_effect=fake_run), \
                mock.patch.object(E2E.time, "sleep", return_value=None):
            self.assertIsNone(E2E.macos_system_foreground(log))
        scripts = [call[-1] for call in calls if call[0] == "/usr/bin/osascript"]
        defocused = next(index for index, script in enumerate(scripts) if 'name is "Finder"' in script)
        activated = next(index for index, script in enumerate(scripts)
                         if "set frontmost" in script and "unix id is 4242" in script)
        self.assertLess(defocused, activated)
        self.assertEqual([line[1] for line in log.lines], ["defocus", "foreground"])

    def test_macos_foreground_times_out_when_frontmost_has_no_key_window(self):
        state = {"frontmost": False, "key": False}

        def fake_run(command, **kwargs):
            if command[:2] == ["ps", "-axo"]:
                return subprocess.CompletedProcess(command, 0, "4242 /Users/x/target/debug/nsh-app-y-macos-host\n", "")
            script = command[-1]
            if "set frontmost" in script and "unix id is 4242" in script:
                state["frontmost"] = True
                return subprocess.CompletedProcess(command, 0, "", "")
            if "return frontmost of p" in script:
                return subprocess.CompletedProcess(command, 0, "true" if state["frontmost"] else "false", "")
            return subprocess.CompletedProcess(
                command, 0, "true" if state["frontmost"] and state["key"] else "false", "")

        with mock.patch.object(E2E.sys, "platform", "darwin"), \
                mock.patch.object(E2E, "run_child", side_effect=fake_run), \
                mock.patch.object(E2E.time, "sleep", return_value=None), \
                mock.patch.object(E2E.time, "monotonic", side_effect=[0, 0, 20]):
            failure = E2E.macos_system_foreground(FakeLog(), timeout=10)
        self.assertIsNotNone(failure)
        self.assertIn("did not foreground", failure)
        self.assertTrue(state["frontmost"], "the process did come to the front; only the key window was missing")

    def test_macos_foreground_a_ps_timeout_is_a_clear_failure(self):
        def fake_run(command, **kwargs):
            raise subprocess.TimeoutExpired(command, 10)

        with mock.patch.object(E2E.sys, "platform", "darwin"), \
                mock.patch.object(E2E, "run_child", side_effect=fake_run):
            failure = E2E.macos_system_foreground(FakeLog())
        self.assertIsNotNone(failure)
        self.assertIn("could not scan the host processes", failure)

    def test_macos_foreground_without_a_host_process_is_a_clear_failure(self):
        def fake_run(command, **kwargs):
            return subprocess.CompletedProcess(command, 0, "", "")

        with mock.patch.object(E2E.sys, "platform", "darwin"), \
                mock.patch.object(E2E, "run_child", side_effect=fake_run):
            failure = E2E.macos_system_foreground(FakeLog())
        self.assertIsNotNone(failure)
        self.assertIn("no running app host process", failure)

    def test_macos_foreground_with_several_host_processes_is_a_clear_failure(self):
        def fake_run(command, **kwargs):
            if command[:2] == ["ps", "-axo"]:
                return subprocess.CompletedProcess(
                    command, 0, "4242 /Users/x/target/debug/nsh-app-y-macos-host\n"
                                "4343 /Users/x/target/debug/nsh-app-y-macos-host\n", "")
            return subprocess.CompletedProcess(command, 0, "", "")

        with mock.patch.object(E2E.sys, "platform", "darwin"), \
                mock.patch.object(E2E, "run_child", side_effect=fake_run):
            failure = E2E.macos_system_foreground(FakeLog())
        self.assertIsNotNone(failure)
        self.assertIn("several host processes", failure)

    def test_macos_host_scan_ignores_shells_and_keeps_a_host_path_with_a_space_whole(self):
        def fake_run(command, **kwargs):
            lines = (
                # `comm` names the process executable without its arguments: the launch chain's shells are not the app.
                "4100 bash\n"
                "4101 /bin/bash\n"
                # The one real host, installed below a directory whose name contains a space.
                "4242 /Users/x/target folder/debug/nsh-app-y-macos-host\n"
            )
            return subprocess.CompletedProcess(command, 0, lines, "")

        with mock.patch.object(E2E, "run_child", side_effect=fake_run):
            self.assertEqual(E2E.macos_host_pids(), [4242])

    def test_macos_foreground_an_osascript_refusal_is_a_clear_failure(self):
        def fake_run(command, **kwargs):
            if command[:2] == ["ps", "-axo"]:
                return subprocess.CompletedProcess(command, 0, "4242 /Users/x/target/debug/nsh-app-y-macos-host\n", "")
            return subprocess.CompletedProcess(command, 1, "", "not allowed assistive access")

        with mock.patch.object(E2E.sys, "platform", "darwin"), \
                mock.patch.object(E2E, "run_child", side_effect=fake_run):
            failure = E2E.macos_system_foreground(FakeLog())
        self.assertIsNotNone(failure)
        self.assertIn("not allowed assistive access", failure)

    def test_macos_foreground_times_out_when_the_process_stays_in_the_background(self):
        def fake_run(command, **kwargs):
            if command[:2] == ["ps", "-axo"]:
                return subprocess.CompletedProcess(command, 0, "4242 /Users/x/target/debug/nsh-app-y-macos-host\n", "")
            return subprocess.CompletedProcess(command, 0, "false", "")

        with mock.patch.object(E2E.sys, "platform", "darwin"), \
                mock.patch.object(E2E, "run_child", side_effect=fake_run), \
                mock.patch.object(E2E.time, "sleep", return_value=None), \
                mock.patch.object(E2E.time, "monotonic", side_effect=[0, 0, 20, 20, 30, 30, 40]):
            failure = E2E.macos_system_foreground(FakeLog(), timeout=10)
        self.assertIsNotNone(failure)
        self.assertIn("did not foreground", failure)


class FakeLog:
    def __init__(self):
        self.lines = []

    def line(self, verb, target, result, ms):
        self.lines.append((verb, target, result))


class IosSystemSimctlTests(unittest.TestCase):
    """#1044 box 7: the iOS lock path's simctl transitions are bounded, target the run's own
    device, and relaunch through the same agent path as the first launch."""

    UDID = "AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE"

    def run_capture(self, result=None, error=None):
        calls = []

        def capture(command, **kwargs):
            calls.append((list(command), kwargs))
            if error is not None:
                raise error
            return result or subprocess.CompletedProcess(command, 0, "", "")

        return calls, capture

    def test_simctl_carries_a_timeout(self):
        calls, capture = self.run_capture()
        with mock.patch.object(E2E.subprocess, "run", capture):
            error = E2E.ios_system_simctl("background", self.UDID, FakeLog())
        self.assertIsNone(error)
        self.assertTrue(calls, "simctl was not invoked")
        for _, kwargs in calls:
            self.assertIn("timeout", kwargs, "the simctl call has no timeout")
            self.assertGreater(kwargs["timeout"], 0)

    def test_a_simctl_timeout_is_a_clear_failure(self):
        error = subprocess.TimeoutExpired(["xcrun"], 30)
        _, capture = self.run_capture(error=error)
        with mock.patch.object(E2E.subprocess, "run", capture):
            failure = E2E.ios_system_simctl("background", self.UDID, FakeLog())
        self.assertIsNotNone(failure)
        self.assertIn("background", failure)
        self.assertIn("timed out", failure.lower())

    def test_the_run_own_device_is_targeted_never_the_booted_literal(self):
        calls, capture = self.run_capture()
        with mock.patch.object(E2E.subprocess, "run", capture):
            E2E.ios_system_simctl("background", self.UDID, FakeLog())
        self.assertTrue(calls, "simctl was not invoked")
        for command, _ in calls:
            self.assertIn(self.UDID, command)
            self.assertNotIn("booted", command)

    def test_a_missing_device_is_a_clear_failure_before_any_call(self):
        calls, capture = self.run_capture()
        with mock.patch.object(E2E.subprocess, "run", capture):
            failure = E2E.ios_system_simctl("background", None, FakeLog())
        self.assertIsNotNone(failure)
        self.assertIn("device", failure.lower())
        self.assertFalse(calls, "simctl ran without a device")

    def test_foreground_relaunches_through_the_agent_path_not_bare_simctl(self):
        calls, capture = self.run_capture()
        relaunch = mock.Mock(return_value=None)
        with mock.patch.object(E2E.subprocess, "run", capture):
            error = E2E.ios_system_simctl("foreground", self.UDID, FakeLog(), relaunch=relaunch)
        self.assertIsNone(error)
        relaunch.assert_called_once()
        for command, _ in calls:
            self.assertNotIn("launch", command,
                             "the foreground relaunch started the bundle directly, outside nsh-run-agent")

    def test_a_relaunch_failure_is_the_failure(self):
        relaunch = mock.Mock(return_value="the agent path refused")
        with mock.patch.object(E2E.subprocess, "run", self.run_capture()[1]):
            failure = E2E.ios_system_simctl("foreground", self.UDID, FakeLog(), relaunch=relaunch)
        self.assertIsNotNone(failure)
        self.assertIn("the agent path refused", failure)

    def test_foreground_without_the_agent_path_is_a_clear_failure(self):
        calls, capture = self.run_capture()
        with mock.patch.object(E2E.subprocess, "run", capture):
            failure = E2E.ios_system_simctl("foreground", self.UDID, FakeLog())
        self.assertIsNotNone(failure)
        self.assertIn("nsh-run-agent", failure)
        for command, _ in calls:
            self.assertNotIn("launch", command)




if __name__ == "__main__":
    unittest.main()


class LinuxWindowSizingTests(unittest.TestCase):
    """size_linux_window: xdotool sizing of the Linux window, with subprocess and time patched (no X server)."""

    def env(self, **overrides):
        base = {"DISPLAY": ":0", "PATH": os.environ.get("PATH", "")}
        base.pop("WAYLAND_DISPLAY", None)
        base.pop("XDG_SESSION_TYPE", None)
        base.update(overrides)
        return base

    def log(self):
        return SimpleNamespace(line=lambda *a, **k: None)

    def run_result(self, stdout="", code=0):
        return subprocess.CompletedProcess(args=[], returncode=code, stdout=stdout, stderr="")

    def patch_common(self, env, which=True):
        patches = [mock.patch.dict(os.environ, env, clear=True),
                   mock.patch.object(E2E.shutil, "which", return_value="/usr/bin/xdotool" if which else None),
                   mock.patch.object(E2E.time, "sleep", lambda s: None)]
        for patcher in patches:
            patcher.start()
            self.addCleanup(patcher.stop)

    def test_missing_xdotool_returns_false_instantly(self):
        self.patch_common(self.env(), which=False)
        report = {}
        with mock.patch.object(E2E.subprocess, "run", side_effect=AssertionError("must not run")):
            self.assertFalse(E2E.size_linux_window(self.log(), report=report))
        self.assertIn("xdotool", report["window_sized"])

    def test_wayland_skips_without_calling_xdotool(self):
        self.patch_common(self.env(WAYLAND_DISPLAY="wayland-1"))
        with mock.patch.object(E2E.subprocess, "run", side_effect=AssertionError("must not run")):
            self.assertFalse(E2E.size_linux_window(self.log(), report={}))
        self.patch_common(self.env(XDG_SESSION_TYPE="wayland"))
        with mock.patch.object(E2E.subprocess, "run", side_effect=AssertionError("must not run")):
            self.assertFalse(E2E.size_linux_window(self.log(), report={}))

    def test_no_display_skips(self):
        env = self.env()
        env.pop("DISPLAY")
        self.patch_common(env)
        with mock.patch.object(E2E.subprocess, "run", side_effect=AssertionError("must not run")):
            self.assertFalse(E2E.size_linux_window(self.log(), report={}))

    def test_no_window_costs_about_five_seconds(self):
        self.patch_common(self.env())
        sleeps = []
        with mock.patch.object(E2E.subprocess, "run", return_value=self.run_result("")) as run, \
             mock.patch.object(E2E.time, "monotonic", side_effect=[0, 1, 2, 3, 4, 5.1, 6, 7, 8]):
            report = {}
            self.assertFalse(E2E.size_linux_window(self.log(), report=report))
        self.assertIn("no window", report["window_sized"])
        self.assertIn("the narrow layout is not certain", report["window_sized"])
        self.assertLessEqual(len(sleeps), 12)

    def test_no_window_wide_run_uses_wide_layout_wording(self):
        self.patch_common(self.env())
        with mock.patch.object(E2E.subprocess, "run", return_value=self.run_result("")), \
             mock.patch.object(E2E.time, "monotonic", side_effect=[0, 1, 2, 3, 4, 5.1, 6, 7, 8]):
            report = {}
            self.assertFalse(E2E.size_linux_window(self.log(), width=1400, height=880, layout="wide", report=report))
        self.assertIn("the wide layout is not certain", report["window_sized"])

    def test_search_uses_class_and_title_never_bare_name(self):
        self.patch_common(self.env())
        seen = []
        def fake_run(cmd, **kwargs):
            seen.append(cmd)
            if "search" in cmd:
                return self.run_result("123\n")
            if "windowsize" in cmd:
                return self.run_result("")
            return self.run_result("  Geometry: 448x844\n")
        with mock.patch.object(E2E.subprocess, "run", side_effect=fake_run):
            self.assertTrue(E2E.size_linux_window(self.log(), report={}))
        search = seen[0]
        self.assertIn("--onlyvisible", search)
        self.assertIn("--classname", search)
        self.assertIn("dev.goldcoders.bir", search)
        self.assertNotIn("--pid", search)
        self.assertNotIn("--name", search)

    def test_success_after_geometry_matches(self):
        self.patch_common(self.env())
        report = {}
        def fake_run(cmd, **kwargs):
            if "search" in cmd:
                return self.run_result("123\n")
            if "windowsize" in cmd:
                return self.run_result("")
            return self.run_result("  Geometry: 448x844\n")
        with mock.patch.object(E2E.subprocess, "run", side_effect=fake_run):
            self.assertTrue(E2E.size_linux_window(self.log(), report=report))
        self.assertIs(report["window_sized"], True)
        self.assertEqual(report["window_size"], "420x844")

    def test_first_id_failing_tries_the_next(self):
        self.patch_common(self.env())
        attempts = []
        def fake_run(cmd, **kwargs):
            if "search" in cmd:
                return self.run_result("111\n222\n")
            if "windowsize" in cmd:
                attempts.append(cmd[2])
                return self.run_result("", code=1 if cmd[2] == "111" else 0)
            return self.run_result("  Geometry: 448x844\n")
        with mock.patch.object(E2E.subprocess, "run", side_effect=fake_run):
            self.assertTrue(E2E.size_linux_window(self.log(), report={}))
        self.assertIn("111", attempts)
        self.assertIn("222", attempts)

    def test_geometry_mismatch_keeps_trying_then_fails(self):
        self.patch_common(self.env())
        ticks = iter([0] + [i * 0.6 for i in range(1, 40)])
        def fake_run(cmd, **kwargs):
            if "search" in cmd:
                return self.run_result("123\n")
            if "windowsize" in cmd:
                return self.run_result("")
            return self.run_result("  Geometry: 1412x871\n")
        with mock.patch.object(E2E.subprocess, "run", side_effect=fake_run), \
             mock.patch.object(E2E.time, "monotonic", side_effect=lambda: next(ticks, 99)):
            report = {}
            self.assertFalse(E2E.size_linux_window(self.log(), report=report))
        self.assertIn("would not take", report["window_sized"])
        self.assertIn("the narrow layout is not certain", report["window_sized"])

    def test_wide_geometry_accepts_the_same_frame_allowance(self):
        self.patch_common(self.env())
        seen = []
        def fake_run(cmd, **kwargs):
            seen.append(cmd)
            if "search" in cmd:
                return self.run_result("123\n")
            if "windowsize" in cmd:
                return self.run_result("")
            return self.run_result("  Geometry: 1448x928\n")
        with mock.patch.object(E2E.subprocess, "run", side_effect=fake_run):
            self.assertTrue(E2E.size_linux_window(self.log(), width=1400, height=880, layout="wide", report={}))
        resize = next(cmd for cmd in seen if "windowsize" in cmd)
        self.assertEqual(resize[-2:], ["1400", "880"])

    def test_linux_window_key_validates_wide_only(self):
        with tempfile.TemporaryDirectory() as folder:
            write(folder, "shot.wants", "wait_until gate-start --timeout-ms 100\n")
            cases = (("absent", None, False), ("wide", "wide", False), ("narrow", "narrow", True),
                     ("dimensions", "1300x800", True), ("boolean", True, True))
            for label, value, refused in cases:
                with self.subTest(label=label):
                    suite = suite_of(folder, [{"name": "shot", "file": "shot.wants"}])
                    if label != "absent":
                        suite["linux_window"] = value
                    problems = E2E.check_suite(suite)
                    if refused:
                        self.assertIn('suite "linux_window" may only be "wide"', problems)
                    else:
                        self.assertEqual(problems, [])

    def test_linux_window_size_defaults_narrow_and_wide_uses_the_app_default(self):
        config = json.loads((ROOT / "nsh" / "nsh.json").read_text(encoding="utf-8"))
        configured = (config["window"]["defaultSize"]["width"], config["window"]["defaultSize"]["height"])
        self.assertEqual(E2E.linux_window_size({}), (420, 844))
        self.assertEqual(E2E.linux_window_size({"linux_window": "wide"}), configured)

    def test_wide_window_config_errors_are_suite_errors_before_launch(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "nsh").mkdir()
            write(folder, "shot.wants", "wait_until gate-start --timeout-ms 100\n")
            suite = suite_of(folder, [{"name": "shot", "file": "shot.wants"}])
            suite["linux_window"] = "wide"
            invalid_configs = (
                '{"window": {}}',
                '{"window": {"defaultSize": {"height": 800}}}',
                '{"window": {"defaultSize": {"width": "1300", "height": 800}}}',
                '{"window": {"defaultSize": {"width": 1300, "height": "800"}}}',
                '{"window": {"defaultSize": {"width": 1300.5, "height": 800}}}',
            )
            for text in invalid_configs:
                with self.subTest(text=text):
                    (root / "nsh" / "nsh.json").write_text(text, encoding="utf-8")
                    with mock.patch.object(E2E, "ROOT", root):
                        with self.assertRaises(E2E.SuiteError) as raised:
                            E2E.check_suite(suite)
                    self.assertIn("nsh.json", str(raised.exception))
                    self.assertIn("window.defaultSize", str(raised.exception))

    def test_maybe_size_linux_window_dispatches_only_linux_launches(self):
        calls = []
        def fake_size(log, width, height, layout="narrow", report=None):
            calls.append((width, height, layout, report))
            return True
        config = json.loads((ROOT / "nsh" / "nsh.json").read_text(encoding="utf-8"))
        configured = (config["window"]["defaultSize"]["width"], config["window"]["defaultSize"]["height"])
        with mock.patch.object(E2E, "size_linux_window", fake_size):
            report = {}
            args = SimpleNamespace(target="linux", no_launch=False)
            self.assertTrue(E2E.maybe_size_linux_window(args, {"linux_window": "wide"}, self.log(), report))
            self.assertEqual(calls, [(*configured, "wide", report)])
            calls.clear()
            self.assertTrue(E2E.maybe_size_linux_window(args, {}, self.log(), report))
            self.assertEqual(calls, [(420, 844, "narrow", report)])
            calls.clear()
            for target, no_launch in (("macos", False), ("windows", False), ("linux", True)):
                with self.subTest(target=target, no_launch=no_launch):
                    skipped = SimpleNamespace(target=target, no_launch=no_launch)
                    self.assertFalse(E2E.maybe_size_linux_window(skipped, {"linux_window": "wide"}, self.log(), report))
            self.assertEqual(calls, [])

    def test_window_summary_note_names_the_size_only_for_wide_suites(self):
        config = json.loads((ROOT / "nsh" / "nsh.json").read_text(encoding="utf-8"))
        configured = f"{config['window']['defaultSize']['width']}x{config['window']['defaultSize']['height']}"
        self.assertEqual(E2E.window_summary_note({"window_layout": "wide", "window_size": configured, "window_sized": True}),
                         f". Window {configured}")
        self.assertEqual(E2E.window_summary_note({"window_layout": "wide", "window_size": configured,
                                                  "window_sized": "skipped: DISPLAY is not set"}),
                         f". Window {configured} sizing: skipped: DISPLAY is not set")
        self.assertEqual(E2E.window_summary_note({"window_layout": "narrow", "window_size": "420x844",
                                                  "window_sized": True}), "")
        self.assertEqual(E2E.window_summary_note({"window_layout": "narrow", "window_size": "420x844",
                                                  "window_sized": "skipped: DISPLAY is not set"}),
                         ". Window sizing: skipped: DISPLAY is not set")
        self.assertEqual(E2E.window_summary_note({"window_sized": "skipped: DISPLAY is not set"}),
                         ". Window sizing: skipped: DISPLAY is not set")
        self.assertEqual(E2E.window_summary_note({}), "")

    def test_the_call_site_uses_suite_window_dispatch(self):
        text = (ROOT / "scripts" / "e2e" / "runner.py").read_text(encoding="utf-8")
        self.assertIn("maybe_size_linux_window(args, suite, log, header)", text)


