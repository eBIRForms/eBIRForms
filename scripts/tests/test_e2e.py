"""scripts/e2e: the end-to-end runner's pure parts, and one recipe run against a stand-in gpui-agent (no app, no device).

Fixtures: fixtures/e2e/snapshot-macos-1601c.json is a real `gpui-agent snapshot` of the app's macOS window (a 1601C
return, from try/money-box-agent-input at ed434e02, docs/proof/money-box-agent-input/calls/ui-expanded.json).
fixtures/e2e/snapshot-phone-2551q.json is written by hand in the strict adapter's shape (no phone snapshot was
recorded on a proof branch): it has the `system-keyboard` node a host with feature software_keyboard reports.
"""
import importlib.util
import json
import os
import stat
import subprocess
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("e2e_runner", ROOT / "scripts" / "e2e" / "runner.py")
E2E = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(E2E)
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


def without_keyboard_hide(data):
    data = dict(data)
    data["steps"] = [step for step in data["steps"]
                     if not (step.get("op") == "system" and step.get("action") == "keyboard_hide")]
    return data


def assert_minus_keyboard_hide_equals(testcase, phone_file, copy_file):
    folder = ROOT / "agent-recipes" / "e2e"
    phone = json.loads((folder / phone_file).read_text(encoding="utf-8"))
    copy = json.loads((folder / copy_file).read_text(encoding="utf-8"))
    expected = without_keyboard_hide(phone)
    testcase.assertEqual(expected["steps"], copy["steps"], copy_file)
    testcase.assertEqual({key: value for key, value in expected.items() if key != "name"},
                         {key: value for key, value in copy.items() if key != "name"}, copy_file)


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
        self.assertLess(recipe.index("unset BIR_SFTP_LIVE"), recipe.index("source scripts/dotenv-skip-guard.sh"))
        self.assertLess(recipe.index("source scripts/dotenv-skip-guard.sh"), recipe.index("exec nsh run"))
        self.assertIn('if [ -n "${BIR_AUTH_BYPASS:-}" ]; then android_dev_env=', recipe)
        self.assertIn("SIMCTL_CHILD_BIR_AUTH_BYPASS", recipe)
        for name in ("BIR_AUTH_BYPASS", "BIR_SFTP_LIVE", "BIR_SFTP_HOST", "BIR_RELAY_URL", "BUWIZ_SERVER_URL",
                     "BIR_DATABASE_PATH"):
            self.assertIn(name, recipe)

    def test_the_windows_nsh_test_recipe_exports_the_dotenv_guard(self):
        body = (ROOT / "justfile").read_text(encoding="utf-8")
        recipe = body[body.index("[windows]\nnsh-test"):body.index("[macos]\nnsh-test") \
            if "[macos]\nnsh-test" in body else len(body)]
        assignment = "$env:BIR_DOTENV_SKIP = "
        self.assertIn(assignment, recipe)
        self.assertLess(recipe.index("Remove-Item Env:BIR_SFTP_LIVE"), recipe.index(assignment))
        self.assertLess(recipe.index(assignment), recipe.index("cargo test"))
        for name in ("BIR_SFTP_LIVE", "BIR_DATABASE_PATH", "BUWIZ_NO_KEYCHAIN", "EBIR_TEST_ENV",
                     "BIR_AUTH_BYPASS", "BIR_SFTP_DRY_RUN", "BUWIZ_SERVER_URL"):
            self.assertIn(f"'{name}'", recipe)

    def test_the_windows_agent_recipe_exports_the_dotenv_guard_after_its_env_changes(self):
        body = (ROOT / "justfile").read_text(encoding="utf-8")
        recipe = body[body.index("[windows]\nnsh-run-agent target"):body.index("# Starts the app with nsh-run-agent")]
        self.assertIn("BIR_DOTENV_SKIP", recipe)
        self.assertIn("BIR_LAUNCH_REMOVE", recipe)
        self.assertLess(recipe.index("foreach ($name in 'BIR_SFTP_LIVE'"), recipe.index("BIR_DOTENV_SKIP"))
        self.assertLess(recipe.index("BIR_DOTENV_SKIP"), recipe.index("nsh run --target"))
        self.assertIn("if ($env:BIR_AUTH_BYPASS)", recipe)
        for name in ("BIR_AUTH_BYPASS", "BIR_SFTP_LIVE", "BIR_SFTP_HOST", "BIR_RELAY_URL", "BUWIZ_SERVER_URL",
                     "BIR_DATABASE_PATH"):
            self.assertIn(name, recipe)


class FileTests(unittest.TestCase):
    def test_files_other_programs_wrote_are_masked_and_the_scratch_database_removed(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            log = E2E.RunLog(None, secrets_=["s3cret"], echo=False)
            receipt = write(folder, "receipt.json", '{"error": "token s3cret refused"}')
            E2E.redact_file(receipt, log)
            self.assertNotIn("s3cret", receipt.read_text())
            db = folder / "e2e.db"
            for path in (db, Path(f"{db}-wal"), Path(f"{db}-shm")):
                path.write_text("x")
            E2E.remove_scratch(db, log)
            self.assertEqual(sorted(p.name for p in folder.iterdir()), ["receipt.json"])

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
        self.assertEqual(tax_year["android"], "tax-year-android.json")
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
            check = next(i for i, step in enumerate(steps) if step.get("target") == "fp-check")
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
            self.assertEqual(len(hides), 2, android_file)
        for linux_file in ("queue-linux.json", "queue-send-linux.json"):
            linux_steps = E2E.recipe_steps(ROOT / "agent-recipes" / "e2e" / linux_file)
            self.assertNotIn("system", [step.get("op") for step in linux_steps], linux_file)
        money = E2E.recipe_steps(ROOT / "agent-recipes" / "e2e" / "money-boxes-paced-phone.json")
        self.assertEqual((money[0].get("op"), money[0].get("target"), money[0].get("timeout_ms")),
                         ("wait_until", "fp-frm2551Qv2018:amendedRtn_1", 8000))
        self.assertEqual((money[1].get("op"), money[1].get("target")),
                         ("click", "fp-frm2551Qv2018:amendedRtn_1"))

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

    def test_every_queue_variant_answers_item_20_before_check(self):
        # The fresh Q2/Q3 returns are past their deadlines, so the late-filing path asks for the EOPT
        # tier ("Missing in tax profile ... Answer it at Item 20, then queue."). The answer card saves
        # the tier to the tax profile once, and it renders only while the profile lacks the tier, so the
        # click is fatal wherever the card is absent (the recipe format has no optional step). queue-send
        # therefore runs before queue and answers both profile-fact cards itself: the cards are certain
        # to be there whether it runs in the suite or alone on a scratch database, and queue reads the
        # saved facts back from the profile without any card click of its own.
        suite = E2E.load_suite("smoke")
        order = [entry["name"] for entry in suite["recipes"]]
        self.assertLess(order.index("queue-send"), order.index("queue"),
                        "queue-send runs before queue so its card answers are always there")
        files = []
        for name in ("queue-send",):
            entry = next(entry for entry in suite["recipes"] if entry["name"] == name)
            files += sorted({value for key, value in entry.items()
                             if key in ("desktop", "windows", "linux", "macos", "phone", "android", "ios", "file")
                             and isinstance(value, str)})
        self.assertTrue(files)
        for file in files:
            with self.subTest(file=file):
                steps = E2E.recipe_steps(suite["_dir"] / file)
                text = [json.dumps(step) for step in steps]
                check = next(i for i, step in enumerate(text) if "fp-check" in step)
                answers = [i for i, step in enumerate(text)
                           if "fp-ask-eopt_tier-choices" in step and ("click" in step or "\"click\"" in step)]
                self.assertTrue(answers and answers[0] < check,
                                f"{file} answers the EOPT tier at Item 20 before Check")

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
        for file, needle in (("queue-desktop.json", "fp-set-profile-income_tax_election"),
                             ("queue-linux.json", "fp-election-eight_percent"),
                             ("queue-phone.json", "fp-election-eight_percent"),
                             ("queue-android.json", "fp-election-eight_percent")):
            self.assertIn(needle, (base / file).read_text(encoding="utf-8"), file)
        fresh_windows = (base / "queue-windows.wants").read_text(encoding="utf-8")
        self.assertIn("fp-ask-tax_classification-choices", fresh_windows)
        self.assertIn("fp-ask-eopt_tier-choices", fresh_windows)

    def test_linux_queue_files_are_the_android_files_minus_keyboard_hide(self):
        for android_file, linux_file in (("queue-android.json", "queue-linux.json"),
                                         ("queue-send-android.json", "queue-send-linux.json"),
                                         ("queue-after-send-android.json", "queue-after-send-linux.json")):
            with self.subTest(linux=linux_file):
                assert_minus_keyboard_hide_equals(self, android_file, linux_file)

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
        self.assertEqual(E2E.check_suite(suite), [])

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
            with mock.patch.object(E2E, "fresh_android"), \
                    mock.patch.object(E2E, "launch", return_value=None), \
                    mock.patch.object(E2E, "wait_for", side_effect=[hello, True]), \
                    mock.patch.object(E2E, "app_database", return_value="test"), \
                    mock.patch.object(E2E, "installed_cli_version", return_value="0.5.0"), \
                    mock.patch.object(E2E, "git_head", return_value="test"), \
                    mock.patch.object(E2E, "run_entry", return_value=result) as run_entry:
                self.assertEqual(E2E.run(args), 0)
            run_entry.assert_called_once()
            self.assertEqual(run_entry.call_args[0][1]["name"], "setup-start")

    def test_android_420s_home_steps_are_gated_on_the_host_feature(self):
        """The real android-420 suite: a host without system.background (every pinned host today) skips the
        money-home recipe with a plain line instead of dying unsupported_op inside it."""
        suite = E2E.load_suite(str(ROOT / "agent-recipes" / "e2e" / "android-420.json"))
        entry = next(r for r in suite["recipes"] if r["name"] == "money-home")
        base = {"features": [], "allow_send": False, "env": {}, "cli_version": "0.4.1"}
        context = {**base, "target": "android", "form_factor": "phone"}
        file, note, status = E2E.plan_entry(entry, suite, context)
        self.assertEqual((file, status), (None, "needs"))
        self.assertIn("system.background", note)
        # A host listing the feature runs it.
        file, note, status = E2E.plan_entry(entry, suite, {**context, "features": ["system.background"]})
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


if __name__ == "__main__":
    unittest.main()
