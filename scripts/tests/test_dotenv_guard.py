"""The test guard, end to end: one shared names file, the Unix and Windows prologues that both read it,
and a real `just` run against a real planted repository .env proving no guard-listed name reaches the
test processes (#751). Invented placeholder values only."""

import os
import re
import shutil
import subprocess
import unittest
from pathlib import Path

from shell_util import script_bash

ROOT = Path(__file__).resolve().parent.parent.parent
JUSTFILE = (ROOT / "justfile").read_text(encoding="utf-8")
PLANTED_VALUE = "invented-not-a-real-value"


def guard_names():
    names = []
    for line in (ROOT / "scripts" / "test-guard-names.txt").read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line and not line.startswith("#"):
            names.extend(line.split())
    return names


NAMES = guard_names()


def guarded_recipes():
    """Every justfile recipe whose unix body sources the shared dotenv guard, derived from the justfile
    itself so a new guarded recipe is tested here without being added to a list by hand."""
    guarded = []
    for match in re.finditer(r"(?m)^([a-z][a-z0-9-]*)[^:\n]*:[^\n]*\n((?:    .*\n|\n)+)", JUSTFILE):
        name, body = match.group(1), match.group(2)
        if "source scripts/dotenv-skip-guard.sh" in body:
            guarded.append(name)
    return sorted(set(guarded))


# Every test or app launch the repository .env must never reach unguarded. `test` and `headless-agent-test`
# run cargo test directly with `set dotenv-load` applying to them, so they must guard like the others (#751).
MUST_GUARD = ("core-plain-test", "nsh-test", "nsh-run", "nsh-run-agent", "nsh-agent-check", "nsh-shots",
              "test", "headless-agent-test")
RECIPES = tuple(guarded_recipes())

# The test recipes (the ones running cargo test) and their Windows variants: these are the recipes the
# review of #751 requires to unset the full list, with pwsh exit-code discipline after every cargo command.
TEST_RECIPES = ("test", "headless-agent-test", "core-plain-test", "nsh-test")


def variant_bodies(name):
    """The recipe's bodies per platform variant: {"unix": ..., "windows": ...} as dedented text."""
    bodies = {}
    pattern = re.compile(r"(?m)^\[(unix|windows|macos|linux)\]\n^" + re.escape(name) + r"\b[^\n]*\n((?:    .*\n|\n)+)")
    for match in pattern.finditer(JUSTFILE):
        bodies[match.group(1)] = match.group(2)
    bare = re.compile(r"(?m)^" + re.escape(name) + r"\b[^\n]*\n((?:    .*\n|\n)+)")
    match = bare.search(JUSTFILE)
    if match and "unix" not in bodies and "windows" not in bodies:
        bodies["any"] = match.group(1)
    return bodies


class SingleSourceTests(unittest.TestCase):
    # The four pins are named in both prologues' re-pin step by design; every other guarded name
    # must come from the one file. Comment lines are stripped before the check.
    PINS = ("EBIR_TEST_ENV", "BIR_AUTH_BYPASS", "BIR_SFTP_DRY_RUN", "BUWIZ_NO_KEYCHAIN")

    def test_the_bash_guard_reads_the_names_file_and_hardcodes_no_name(self):
        script = (ROOT / "scripts" / "dotenv-skip-guard.sh").read_text(encoding="utf-8")
        self.assertIn("test-guard-names.txt", script)
        code = "\n".join(line for line in script.splitlines() if not line.lstrip().startswith("#"))
        for name in NAMES:
            if name in self.PINS:
                continue
            self.assertNotIn(name, code, f"{name} is hardcoded in the bash guard, out of the shared file")

    def test_the_pwsh_prologue_reads_the_same_names_file_and_hardcodes_no_name(self):
        script = (ROOT / "scripts" / "test-guard-prologue.ps1").read_text(encoding="utf-8")
        self.assertIn("test-guard-names.txt", script)
        code = "\n".join(line for line in script.splitlines() if not line.lstrip().startswith("#"))
        for name in NAMES:
            if name in self.PINS:
                continue
            self.assertNotIn(name, code, f"{name} is hardcoded in the pwsh prologue, out of the shared file")

    def test_the_names_file_covers_the_agent_and_print_names(self):
        # Regression pin for the review of #751: the Windows inline lists omitted these.
        for name in ("GPUI_AGENT", "GPUI_AGENT_TOKEN", "GPUI_AGENT_ADDR", "GPUI_AGENT_ALLOW_REMOTE",
                     "NSH_DESKTOP_TEST_MODE", "EBIR_RELAXED_VALIDATION", "BIR_PRINT_OVERRIDES",
                     "BUWIZ_RELAY_SEND", "BIR_SFTP_LIVE", "BIR_DATABASE_PATH"):
            self.assertIn(name, NAMES)

    def test_no_justfile_recipe_hardcodes_a_skip_list_array(self):
        # A second copy of the list in a recipe body is exactly the divergence the one-file rule forbids.
        self.assertNotIn("@('BUWIZ_NO_KEYCHAIN'", JUSTFILE)
        self.assertNotIn("foreach ($name in @(", JUSTFILE)


class RecipeDerivationTests(unittest.TestCase):
    def test_every_recipe_that_must_be_guarded_is_derived(self):
        for name in MUST_GUARD:
            with self.subTest(recipe=name):
                self.assertIn(name, RECIPES,
                              f"{name} does not source scripts/dotenv-skip-guard.sh (derived from the justfile)")

    def test_windows_test_recipes_dot_source_the_shared_prologue(self):
        for name in TEST_RECIPES:
            bodies = variant_bodies(name)
            if "windows" not in bodies:
                continue
            with self.subTest(recipe=name):
                self.assertIn(". ./scripts/test-guard-prologue.ps1", bodies["windows"],
                              f"{name}'s Windows body does not use the shared prologue")

    def test_pwsh_test_recipes_check_the_exit_code_after_every_cargo_command(self):
        # Regression pin for the review of #751: two cargo commands in one pwsh script without a check
        # hid a failing first command behind a passing second. nsh-test collects failures instead, which
        # is the same discipline in another shape.
        for name in TEST_RECIPES:
            bodies = variant_bodies(name)
            if "windows" not in bodies:
                continue
            body = bodies["windows"]
            lines = body.splitlines()
            for index, line in enumerate(lines):
                stripped = line.strip()
                if not re.match(r"^cargo (test|run|check|build|clippy)\b", stripped):
                    continue
                following = "\n".join(lines[index + 1: index + 4])
                with self.subTest(recipe=name, line=stripped):
                    self.assertTrue(
                        "if ($LASTEXITCODE)" in following or "$failed" in following,
                        f"{name}: `{stripped}` has no exit-code check before the next command")

    def test_unix_test_recipes_source_the_guard_before_the_first_cargo(self):
        for name in TEST_RECIPES:
            bodies = variant_bodies(name)
            body = bodies.get("unix") or bodies.get("any")
            if body is None:
                continue
            with self.subTest(recipe=name):
                guard_at = body.find("source scripts/dotenv-skip-guard.sh")
                cargo_at = body.find("cargo ")
                self.assertNotEqual(guard_at, -1, f"{name}: no guard source")
                self.assertTrue(cargo_at == -1 or guard_at < cargo_at,
                                f"{name}: the guard must precede the test run")


class SharedListBehaviourTests(unittest.TestCase):
    def bash(self):
        bash = script_bash()
        if bash is None:
            self.skipTest("no bash: on Windows only Git Bash can run these fragments, and none was found")
        return bash

    def test_the_shared_list_keeps_a_callers_own_names(self):
        script = ("BIR_DOTENV_SKIP=SENTINEL_CALLER_KEY\n"
                  "source scripts/dotenv-skip-guard.sh\n"
                  'echo "SKIP=$BIR_DOTENV_SKIP"\n')
        ran = subprocess.run([self.bash(), "-c", script], cwd=ROOT, capture_output=True, text=True, timeout=30)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        self.assertIn("SENTINEL_CALLER_KEY", ran.stdout)
        self.assertIn("BIR_SFTP_LIVE", ran.stdout)

    def test_the_guard_unsets_a_dotenv_loaded_value_and_repins_the_four(self):
        # The review of #751: dotenv-load exports .env into the recipe, and a key already set is skipped by
        # the app's own read — so removal, not only the skip list, is what closes the door. BIR_GUARD_KEEP
        # names survive, because a recipe manages those itself.
        planted = {name: PLANTED_VALUE for name in NAMES}
        planted["EBIR_TEST_ENV"] = "0"  # the smuggle that matters most: a pin inverted
        script_lines = []
        for key, value in planted.items():
            script_lines.append(f"export {key}='{value}'")
        script_lines.append("export BIR_GUARD_KEEP='BIR_DATABASE_PATH'")
        script_lines.append(f"export BIR_DATABASE_PATH='{PLANTED_VALUE}'")
        script_lines.append("source scripts/dotenv-skip-guard.sh")
        for key in NAMES:
            script_lines.append(f'[ -z "${{{key}:-}}" ] || echo "SURVIVES {key}"')
        for pin in ("EBIR_TEST_ENV", "BIR_AUTH_BYPASS", "BIR_SFTP_DRY_RUN", "BUWIZ_NO_KEYCHAIN"):
            script_lines.append(f'[ "${{{pin}:-}}" = 1 ] || echo "PIN-WRONG {pin}"')
        script_lines.append('echo "SKIP=$BIR_DOTENV_SKIP"')
        script = "\n".join(script_lines) + "\n"
        env = dict(os.environ)
        env.pop("BIR_DOTENV_SKIP", None)
        env.pop("BIR_GUARD_KEEP", None)
        ran = subprocess.run([self.bash(), "-c", script], cwd=ROOT, env=env,
                             capture_output=True, text=True, timeout=30)
        self.assertEqual(ran.returncode, 0, ran.stderr[-400:])
        for line in ran.stdout.splitlines():
            self.assertFalse(line.startswith("PIN-WRONG"), f"the guard must re-pin: {line}")
            if line.startswith("SURVIVES"):
                # the pins survive by design (re-exported as 1, checked above); of the rest, only a
                # BIR_GUARD_KEEP name may survive.
                if line in ("SURVIVES " + pin for pin in
                            ("EBIR_TEST_ENV", "BIR_AUTH_BYPASS", "BIR_SFTP_DRY_RUN", "BUWIZ_NO_KEYCHAIN")):
                    continue
                self.assertEqual(line, "SURVIVES BIR_DATABASE_PATH",
                                 f"only a BIR_GUARD_KEEP name may survive: {line}")
        skip = ""
        for line in ran.stdout.splitlines():
            if line.startswith("SKIP="):
                skip = line[len("SKIP="):]
        skip_names = re.split(r"[,\s]+", skip)
        for name in NAMES:
            self.assertIn(name, skip_names, f"{name} missing from BIR_DOTENV_SKIP")


class EndToEndDotenvLoadTests(unittest.TestCase):
    """The proof the review of #751 asked for: EVERY name planted in the repository .env that `just`
    really loads, then the real probe recipes run. The unguarded control must show the names (otherwise
    the plant never loaded and the test proves nothing); the guarded probe must show none."""

    def setUp(self):
        if shutil.which("just") is None:
            self.skipTest("just is not on the PATH")
        self.env_file = ROOT / ".env"
        self.backup = None
        if self.env_file.exists():
            self.backup = self.env_file.read_bytes()

    def tearDown(self):
        if self.backup is not None:
            self.env_file.write_bytes(self.backup)
        elif self.env_file.exists():
            self.env_file.unlink()

    def plant(self):
        lines = [f"{name}={PLANTED_VALUE}" for name in NAMES]
        lines += ["EBIR_TEST_ENV=0", "BIR_SFTP_DRY_RUN=0", "BIR_AUTH_BYPASS=0", "BUWIZ_NO_KEYCHAIN=0"]
        self.env_file.write_text("\n".join(lines) + "\n", encoding="utf-8")

    def run_recipe(self, recipe):
        env = dict(os.environ)
        env.pop("BIR_DOTENV_SKIP", None)
        return subprocess.run(["just", recipe], cwd=ROOT, env=env, capture_output=True, text=True, timeout=120)

    def test_every_planted_name_is_gone_from_the_guarded_probe(self):
        self.plant()
        control = self.run_recipe("_test-guard-probe-unguarded")
        leaked_in_control = [ln for ln in control.stdout.splitlines() if ln.startswith("LEAKED")]
        self.assertTrue(len(leaked_in_control) >= len(NAMES) - 4,
                        f"the control does not prove dotenv-load exported the plant "
                        f"({len(leaked_in_control)} of {len(NAMES)} names visible): {control.stdout[-400:]}")
        guarded = self.run_recipe("_test-guard-probe")
        self.assertEqual(guarded.returncode, 0,
                         f"the guarded probe saw a planted name or a broken guard: {guarded.stdout[-600:]}")
        self.assertIn("clean", guarded.stdout)
        self.assertNotIn("LEAKED", guarded.stdout)


if __name__ == "__main__":
    unittest.main()
