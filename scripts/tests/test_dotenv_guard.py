"""The test guard, end to end: one shared names file, the Unix and Windows prologues that both read it,
real `just` runs in a throwaway directory against a planted .env the test owns, and the real test recipes
run with stand-in commands (#751). Invented placeholder values only. The repository's own .env is never
touched: the planting happens in a temporary directory the test created."""

import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from shell_util import script_bash

ROOT = Path(__file__).resolve().parent.parent.parent
JUSTFILE = (ROOT / "justfile").read_text(encoding="utf-8")
PLANTED_VALUE = "invented-not-a-real-value"
PINS = ("EBIR_TEST_ENV", "BIR_AUTH_BYPASS", "BIR_SFTP_DRY_RUN", "BUWIZ_NO_KEYCHAIN")


def name_file(path):
    """Names in one of the guard list files: first token of every non-comment, non-empty line."""
    names = []
    for line in (ROOT / path).read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line and not line.startswith("#"):
            names.append(line.split()[0])
    return names


NAMES = name_file("scripts/test-guard-names.txt")
INHERIT = name_file("scripts/test-guard-inherit.txt")
REMOVABLE = name_file("scripts/test-guard-removable.txt")
KEEP_AGENT = name_file("scripts/test-guard-keep-agent.txt")


def guarded_recipes():
    """Every justfile recipe whose unix body sources the shared dotenv guard, derived from the justfile
    itself so a new guarded recipe is tested here without being added to a list by hand."""
    guarded = []
    for match in re.finditer(r"(?m)^([a-z][a-z0-9-]*)[^:\n]*:[^\n]*\n((?:    .*\n|\n)+)", JUSTFILE):
        name, body = match.group(1), match.group(2)
        if "source scripts/dotenv-skip-guard.sh" in body:
            guarded.append(name)
    return sorted(set(guarded))


# Every test or app launch the repository .env must never reach unguarded.
MUST_GUARD = ("core-plain-test", "nsh-test", "nsh-run", "nsh-run-agent", "nsh-agent-check", "nsh-shots",
              "test", "headless-agent-test", "nsh-agent-handoff-test")
RECIPES = tuple(guarded_recipes())

# The recipes that run the test suites: these must be proven with a stand-in command, not only probed.
TEST_RECIPES = ("test", "headless-agent-test", "core-plain-test", "nsh-agent-handoff-test", "nsh-test")
# The cargo/nsh recipes whose Windows bodies need exit-code discipline.
CARGO_TEST_RECIPES = ("test", "headless-agent-test", "core-plain-test", "nsh-test")


def variant_bodies(name):
    """The recipe's bodies per platform variant: {"unix": ..., "windows": ...} as indented raw text."""
    bodies = {}
    pattern = re.compile(r"(?m)^\[(unix|windows|macos|linux)\]\n^" + re.escape(name) + r"\b[^\n]*\n((?:    .*\n|\n)+)")
    for match in pattern.finditer(JUSTFILE):
        bodies[match.group(1)] = match.group(2)
    bare = re.compile(r"(?m)^" + re.escape(name) + r"\b[^\n]*\n((?:    .*\n|\n)+)")
    match = bare.search(JUSTFILE)
    if match and not bodies:
        bodies["any"] = match.group(1)
    return bodies


def dedent(body):
    lines = []
    for line in body.splitlines():
        lines.append(line[4:] if line.startswith("    ") else line)
    return "\n".join(lines) + "\n"


class SingleSourceTests(unittest.TestCase):
    def test_the_bash_guard_reads_the_names_file_and_hardcodes_no_name(self):
        script = (ROOT / "scripts" / "dotenv-skip-guard.sh").read_text(encoding="utf-8")
        self.assertIn("test-guard-names.txt", script)
        code = "\n".join(line for line in script.splitlines() if not line.lstrip().startswith("#"))
        for name in NAMES:
            if name in PINS:
                continue
            self.assertNotIn(name, code, f"{name} is hardcoded in the bash guard, out of the shared file")

    def test_the_pwsh_prologue_reads_the_same_names_file_and_hardcodes_no_name(self):
        script = (ROOT / "scripts" / "test-guard-prologue.ps1").read_text(encoding="utf-8")
        self.assertIn("test-guard-names.txt", script)
        code = "\n".join(line for line in script.splitlines() if not line.lstrip().startswith("#"))
        for name in NAMES:
            if name in PINS:
                continue
            self.assertNotIn(name, code, f"{name} is hardcoded in the pwsh prologue, out of the shared file")

    def test_the_names_file_covers_the_agent_relay_device_and_account_names(self):
        for name in ("GPUI_AGENT", "GPUI_AGENT_TOKEN", "GPUI_AGENT_ADDR", "GPUI_AGENT_ALLOW_REMOTE",
                     "NSH_DESKTOP_TEST_MODE", "EBIR_RELAXED_VALIDATION", "BIR_PRINT_OVERRIDES",
                     "BUWIZ_RELAY_SEND", "BIR_SFTP_LIVE", "BIR_DATABASE_PATH", "VERIFICATION_CODE",
                     "BIR_DEVICE_DIR", "BUWIZ_CLOUD_ACCOUNT_FILE", "BUWIZ_PENDING_SIGN_IN_FILE",
                     "BUWIZ_TRUST_KEYS", "BIR_LOG_DIR"):
            self.assertIn(name, NAMES)

    def test_the_agent_keep_list_covers_what_nsh_run_agent_sets_or_requires(self):
        # item b: a mock or test sign-in needs the device folder and the two account files to survive
        # the guard exactly as the recipe or the runner set them — iOS and Android read them back with
        # ${BIR_DEVICE_DIR:?} after the prologue has run.
        for name in ("BIR_DEVICE_DIR", "BUWIZ_CLOUD_ACCOUNT_FILE", "BUWIZ_PENDING_SIGN_IN_FILE",
                     "BIR_AUTH_BYPASS", "BIR_DATABASE_PATH", "GPUI_AGENT_TOKEN", "BUWIZ_SERVER_URL",
                     "BUWIZ_ACCOUNT_URL"):
            self.assertIn(name, KEEP_AGENT, f"{name} missing from test-guard-keep-agent.txt")
        # and every kept name must be a guarded name, or the keep is meaningless
        for name in KEEP_AGENT:
            self.assertIn(name, NAMES, f"{name} is kept but not guarded")

    def test_bypass_mode_clears_the_device_and_account_names_it_does_not_manage(self):
        # the keep list protects what the recipe manages — in bypass mode it manages none of them, so
        # the mode logic itself must clear them, or a planted .env value would survive through the keep.
        unix = JUSTFILE[JUSTFILE.index("nsh-run-agent target db="):]
        unix = unix[:unix.index("exec nsh run")]
        self.assertIn("unset BIR_DEVICE_DIR BUWIZ_CLOUD_ACCOUNT_FILE BUWIZ_PENDING_SIGN_IN_FILE", unix)
        windows = JUSTFILE[JUSTFILE.index("[windows]\nnsh-run-agent target"):]
        self.assertIn("Remove-Item Env:BUWIZ_CLOUD_ACCOUNT_FILE", windows)
        self.assertIn("Remove-Item Env:BUWIZ_PENDING_SIGN_IN_FILE", windows)

    def test_no_justfile_recipe_hardcodes_a_skip_list_array(self):
        self.assertNotIn("@('BUWIZ_NO_KEYCHAIN'", JUSTFILE)
        self.assertNotIn("foreach ($name in @(", JUSTFILE)

    def test_the_removable_and_keep_lists_have_one_source(self):
        # the unix and windows nsh-run-agent both read the shared files; neither carries the inline copy.
        unix = JUSTFILE[JUSTFILE.index("nsh-run-agent target db="):]
        unix = unix[:unix.index("exec nsh run")]
        self.assertIn("test-guard-removable.txt", unix)
        self.assertIn("test-guard-keep-agent.txt", unix)
        self.assertNotIn("BIR_AUTH_BYPASS|BIR_SFTP_LIVE", unix)
        windows = JUSTFILE[JUSTFILE.index("[windows]\nnsh-run-agent target"):]
        self.assertIn("test-guard-removable.txt", windows)
        self.assertIn("test-guard-keep-agent.txt", windows)
        self.assertNotIn("-notin 'BIR_AUTH_BYPASS'", windows)

    def test_every_env_var_the_app_reads_is_guarded_or_explicitly_inherited(self):
        """Derived completeness, not hand-picked: every env::var / var_os string literal in crates/ must
        be in the guard list or in the commented safe-to-inherit list (#751 review)."""
        pattern = re.compile(r'(?:env::var_os|env::var|var_os|option_env!|var)\s*[!\(]?\s*\(?\s*"([A-Z_][A-Z0-9_]+)"')
        missing = {}
        sources = list((ROOT / "crates").rglob("*.rs")) + list((ROOT / "nsh" / "src").rglob("*.rs"))
        for rs in sources:
            try:
                text = rs.read_text(encoding="utf-8")
            except (UnicodeDecodeError, OSError):
                continue
            for match in pattern.finditer(text):
                name = match.group(1)
                if name not in NAMES and name not in INHERIT:
                    missing.setdefault(name, str(rs))
        self.assertEqual({}, missing,
                         "env names the app reads that are in neither list (add to the guard list, or to "
                         "the inherit list with a comment saying why inheriting them is safe)")

    def test_every_inherit_entry_carries_its_comment(self):
        for line in (ROOT / "scripts" / "test-guard-inherit.txt").read_text(encoding="utf-8").splitlines():
            stripped = line.strip()
            if stripped and not stripped.startswith("#"):
                self.assertIn("#", line, f"inherit entry without its reason: {stripped}")


class RecipeDerivationTests(unittest.TestCase):
    def test_every_sourcing_recipe_sets_its_own_keep_list_before_the_guard(self):
        # item a: BIR_GUARD_KEEP must never come from the environment — dotenv-load can fill it from
        # .env, so a recipe that does not overwrite it inherits the attacker's keep list.
        for match in re.finditer(r"(?m)^([a-z][a-z0-9-]*)[^:\n]*:[^\n]*\n((?:    .*\n|\n)+)", JUSTFILE):
            name, body = match.group(1), match.group(2)
            for source_line, keep_line in (("source scripts/dotenv-skip-guard.sh", "export BIR_GUARD_KEEP"),
                                           (". ./scripts/test-guard-prologue.ps1", "$env:BIR_GUARD_KEEP")):
                if source_line not in body:
                    continue
                keep_at = body.find(keep_line)
                source_at = body.find(source_line)
                with self.subTest(recipe=name):
                    self.assertNotEqual(keep_at, -1, f"{name}: does not set BIR_GUARD_KEEP at all")
                    self.assertLess(keep_at, source_at,
                                    f"{name}: BIR_GUARD_KEEP must be set before the guard is sourced")

    def test_unix_test_recipes_point_the_linux_data_folder_at_a_temp_dir(self):
        # item d: HOME and XDG_DATA_HOME choose the app's Linux data folder, so the test recipes pin
        # XDG_DATA_HOME to a throwaway folder instead of inheriting where the developer's data lives.
        for name in ("test", "headless-agent-test", "core-plain-test", "nsh-test"):
            bodies = variant_bodies(name)
            body = bodies.get("unix") or bodies.get("any")
            with self.subTest(recipe=name):
                self.assertIsNotNone(body, f"{name}: no unix body")
                self.assertIn('XDG_DATA_HOME="$(mktemp -d)"', body,
                              f"{name}: must pin XDG_DATA_HOME at a temp folder")

    def test_every_recipe_that_must_be_guarded_is_derived(self):
        for name in MUST_GUARD:
            with self.subTest(recipe=name):
                self.assertIn(name, RECIPES,
                              f"{name} does not source scripts/dotenv-skip-guard.sh (derived from the justfile)")

    def test_windows_test_recipes_dot_source_the_shared_prologue(self):
        for name in CARGO_TEST_RECIPES:
            bodies = variant_bodies(name)
            if "windows" not in bodies:
                continue
            with self.subTest(recipe=name):
                self.assertIn(". ./scripts/test-guard-prologue.ps1", bodies["windows"],
                              f"{name}'s Windows body does not use the shared prologue")

    def test_pwsh_test_recipes_check_the_exit_code_after_every_cargo_command(self):
        # The real patterns only: an immediate `if ($LASTEXITCODE) { exit ... }` or the nsh-test
        # failure collection `$failed += ` — never a bare mention of $failed.
        for name in CARGO_TEST_RECIPES:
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
                        re.search(r"if \(\$LASTEXITCODE\)\s*\{\s*exit", following) or "$failed += " in following,
                        f"{name}: `{stripped}` has no real exit-code check before the next command")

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

    def run_bash(self, script, env=None):
        full_env = dict(os.environ)
        full_env.pop("BIR_DOTENV_SKIP", None)
        full_env.pop("BIR_GUARD_KEEP", None)
        if env:
            full_env.update(env)
        return subprocess.run([self.bash(), "-c", script], cwd=ROOT, env=full_env,
                              capture_output=True, text=True, timeout=60)

    def test_the_shared_list_keeps_a_callers_own_names(self):
        script = ("BIR_DOTENV_SKIP=SENTINEL_CALLER_KEY\n"
                  "source scripts/dotenv-skip-guard.sh\n"
                  'echo "SKIP=$BIR_DOTENV_SKIP"\n')
        ran = self.run_bash(script)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        self.assertIn("SENTINEL_CALLER_KEY", ran.stdout)
        self.assertIn("BIR_SFTP_LIVE", ran.stdout)

    def test_the_guard_unsets_a_dotenv_loaded_value_and_repins_the_four(self):
        planted = {name: PLANTED_VALUE for name in NAMES}
        script_lines = [f"export {key}='{value}'" for key, value in planted.items()]
        script_lines.append("export EBIR_TEST_ENV=0")
        script_lines.append("export BIR_GUARD_KEEP='BIR_DATABASE_PATH'")
        script_lines.append("source scripts/dotenv-skip-guard.sh")
        for key in NAMES:
            script_lines.append(f'[ -z "${{{key}:-}}" ] || echo "SURVIVES {key}"')
        for pin in PINS:
            script_lines.append(f'[ "${{{pin}:-}}" = 1 ] || echo "PIN-WRONG {pin}"')
        script_lines.append('echo "SKIP=$BIR_DOTENV_SKIP"')
        ran = self.run_bash("\n".join(script_lines) + "\n")
        self.assertEqual(ran.returncode, 0, ran.stderr[-400:])
        for line in ran.stdout.splitlines():
            self.assertFalse(line.startswith("PIN-WRONG"), f"the guard must re-pin: {line}")
            if line.startswith("SURVIVES"):
                if line in ("SURVIVES " + pin for pin in PINS):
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


class RealRecipeStandInTests(unittest.TestCase):
    """The proof the review of #751 asked for in item E: not probe recipes — the REAL test recipes'
    own bodies, run with their cargo/test command lines replaced by a stand-in that prints whether
    any guard-listed name is visible. Every name is planted in the environment exactly the way
    `just` (set dotenv-load) would plant it from the repository .env."""

    def bash(self):
        bash = script_bash()
        if bash is None:
            self.skipTest("no bash: on Windows only Git Bash can run these fragments, and none was found")
        return bash

    def stand_in_body(self, name):
        bodies = variant_bodies(name)
        if sys.platform == "win32":
            body = bodies.get("windows") or bodies.get("any")
            self.assertIsNotNone(body, f"{name}: no windows body")
        else:
            body = bodies.get("unix") or bodies.get("macos") or bodies.get("any")
            self.assertIsNotNone(body, f"{name}: no unix body")
        script = dedent(body)
        # drop the shebang line; the harness supplies the shell
        script = "\n".join(line for line in script.splitlines() if not line.strip().startswith("#!")) + "\n"
        # just's interpolations are not run in a stand-in extraction: PYTHON becomes the platform
        # python, the arguments empty
        script = script.replace("{{PYTHON}}", "python" if sys.platform == "win32" else "python3")
        script = re.sub(r"\{\{[^}]*\}\}", "", script)
        probe = str(ROOT / "scripts" / "test_guard_probe.py")
        out_lines = []
        replacements = 0
        for line in script.splitlines():
            stripped = line.strip()
            if re.match(r"^(cargo (test|run)\b|bash nsh/agent/android-handoff\.test\.sh|nsh test\b)", stripped):
                indent = line[: len(line) - len(line.lstrip())]
                out_lines.append(indent + f"python3 -I {probe}")
                replacements += 1
            else:
                out_lines.append(line)
        self.assertGreater(replacements, 0, f"{name}: no test command line to stand in for")
        return "\n".join(out_lines) + "\n", replacements

    def run_body(self, script):
        if sys.platform == "win32":
            if shutil.which("pwsh") is None:
                self.skipTest("pwsh is not on the PATH")
            return ["pwsh", "-NoProfile", "-Command", script]
        return [self.bash(), "-c", script]

    def test_every_real_test_recipe_hides_every_planted_name_from_its_test_commands(self):
        planted = {name: PLANTED_VALUE for name in NAMES}
        planted["EBIR_TEST_ENV"] = "0"
        env = dict(os.environ)
        env.pop("BIR_DOTENV_SKIP", None)
        env.pop("BIR_GUARD_KEEP", None)
        env.update(planted)
        env["GUARD_TEST_NEGATIVE"] = "planted"
        for name in TEST_RECIPES:
            with self.subTest(recipe=name):
                script, replacements = self.stand_in_body(name)
                ran = subprocess.run(self.run_body(script), cwd=ROOT, env=env,
                                     capture_output=True, text=True, timeout=120)
                self.assertEqual(ran.returncode, 0,
                                 f"{name}: a planted name reached its test command: {ran.stdout[-400:]} "
                                 f"{ran.stderr[-200:]}")
                self.assertNotIn("LEAKED", ran.stdout)
                self.assertIn("NEGATIVE-SENTINEL-VISIBLE", ran.stdout,
                              f"{name}: the guard must unset selectively, not everything")
                self.assertGreaterEqual(ran.stdout.count("clean"), replacements,
                                        f"{name}: expected at least {replacements} clean probe runs, got {ran.stdout[-400:]}")


class EndToEndDotenvLoadTests(unittest.TestCase):
    """Every guard name planted in a .env that `just` really loads — in a THROWAWAY directory holding
    a copy of the probe recipes, never the repository's own .env — then the real probe recipes run.
    The unguarded control must show every one of the names (no tolerance); the guarded probe none."""

    def setUp(self):
        if shutil.which("just") is None:
            self.skipTest("just is not on the PATH")

    def make_workspace(self, folder):
        folder = Path(folder)
        (folder / "scripts").mkdir()
        for script in ("test_guard_probe.py", "dotenv-skip-guard.sh", "test-guard-names.txt",
                       "test-guard-prologue.ps1"):
            shutil.copy(ROOT / "scripts" / script, folder / "scripts" / script)
        # the probe recipe blocks, verbatim from the real justfile, plus the settings they need
        header = "set dotenv-load := true\n"
        if 'set windows-shell' in JUSTFILE:
            header += 'set windows-shell := ["pwsh", "-NoProfile", "-c"]\n'
        match = re.search(r"(?m)^PYTHON := [^\n]*\n", JUSTFILE)
        if match:
            header += match.group(0)
        blocks = []
        for probe in ("_test-guard-probe", "_test-guard-probe-unguarded", "_test-exit-standin"):
            for match in re.finditer(
                    r"(?m)^\[private\]\n^\[(?:unix|windows)\]\n^" + re.escape(probe) + r":\n((?:    .*\n|\n)+)",
                    JUSTFILE):
                blocks.append(match.group(0))
        self.assertGreaterEqual(len(blocks), 4, "the probe recipes were not found in the justfile")
        (folder / "justfile").write_text(header + "\n" + "\n".join(blocks), encoding="utf-8")
        lines = [f"{name}={PLANTED_VALUE}" for name in NAMES]
        lines += ["EBIR_TEST_ENV=0", "BIR_SFTP_DRY_RUN=0", "BIR_AUTH_BYPASS=0", "BUWIZ_NO_KEYCHAIN=0"]
        # item a of the review: a planted keep list must never widen the guard — every recipe sets its own.
        lines += ["BIR_GUARD_KEEP=BUWIZ_RELAY_SEND"]
        # the negative control: a name that is not on the list must still reach the process, proving the
        # guard unsets selectively rather than everything.
        lines += ["GUARD_TEST_NEGATIVE=planted"]
        (folder / ".env").write_text("\n".join(lines) + "\n", encoding="utf-8")
        return folder

    def run_recipe(self, folder, recipe):
        env = dict(os.environ)
        env.pop("BIR_DOTENV_SKIP", None)
        env.pop("BIR_GUARD_KEEP", None)
        return subprocess.run(["just", "--justfile", str(folder / "justfile"),
                               "--working-directory", str(folder), recipe],
                              cwd=folder, env=env, capture_output=True, text=True, timeout=120)

    def test_every_planted_name_is_gone_from_the_guarded_probe(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = self.make_workspace(tmp)
            control = self.run_recipe(folder, "_test-guard-probe-unguarded")
            leaked_in_control = [ln for ln in control.stdout.splitlines() if ln.startswith("LEAKED")]
            self.assertEqual(len(leaked_in_control), len(NAMES),
                             f"the control must show EVERY planted name or the plant proves nothing "
                             f"({len(leaked_in_control)} of {len(NAMES)}): {control.stdout[-300:]} "
                             f"{control.stderr[-200:]}")
            guarded = self.run_recipe(folder, "_test-guard-probe")
            self.assertEqual(guarded.returncode, 0,
                             f"the guarded probe saw a planted name or a broken guard: {guarded.stdout[-600:]}")
            self.assertIn("clean", guarded.stdout)
            self.assertNotIn("LEAKED", guarded.stdout)
            self.assertIn("NEGATIVE-SENTINEL-VISIBLE", guarded.stdout,
                          "the guard must unset selectively: GUARD_TEST_NEGATIVE is not on the list")
            self.assertIn("BIR_GUARD_KEEP=BUWIZ_RELAY_SEND",
                          (folder / ".env").read_text(encoding="utf-8"),
                          "the planted keep-list line must be part of this exact .env")

    def test_a_first_failing_command_fails_the_whole_windows_recipe(self):
        if sys.platform != "win32":
            self.skipTest("the pwsh stand-in runs on Windows; CI proves it there")
        with tempfile.TemporaryDirectory() as tmp:
            folder = self.make_workspace(tmp)
            ran = self.run_recipe(folder, "_test-exit-standin")
            self.assertNotEqual(ran.returncode, 0, "a failing first command must fail the recipe")
            self.assertNotIn("STANDIN-REACHED", ran.stdout)


if __name__ == "__main__":
    unittest.main()
