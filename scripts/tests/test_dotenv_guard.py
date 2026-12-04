"""The test-guard design, end to end: test recipes run in an EMPTIED environment — everything not on
scripts/test-env-passthrough.txt is removed — so nothing in a developer's .env can reach a test
process, listed or not (#751). These tests prove: the pass-through list holds no name the app's own
code reads (scanning crates/ and nsh/src, including names read through constants); every test recipe
sources the shared prologue before anything else; and the REAL recipes, run with a stand-in for their
cargo/nsh commands, see exactly the pass-through names plus what the recipe itself sets — no more."""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

try:
    from shell_util import script_bash
except ImportError:  # the module form: python -m unittest scripts.tests.test_dotenv_guard
    from scripts.tests.shell_util import script_bash

ROOT = Path(__file__).resolve().parent.parent.parent
JUSTFILE = (ROOT / "justfile").read_text(encoding="utf-8")
PINS = ("EBIR_TEST_ENV", "BIR_AUTH_BYPASS", "BIR_SFTP_DRY_RUN", "BUWIZ_NO_KEYCHAIN")


def passthrough():
    names, prefixes = [], []
    for line in (ROOT / "scripts" / "test-env-passthrough.txt").read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        name = line.split()[0]
        if name.endswith("*"):
            prefixes.append(name[:-1])
        else:
            names.append(name)
    return names, prefixes


PASS, PREFIXES = passthrough()

def derive_test_recipes():
    """Every justfile recipe whose body sources the shared test prologue IS a test recipe (#751: derive, never
    hard-code, so a new test recipe joins the shape proofs the day it is written)."""
    names = set()
    recipe = re.compile(r"(?m)^(?:\[(?:unix|windows|macos|linux)\]\n)?([a-z][a-z0-9-]*)[^\n]*\n((?:    .*\n|\n)+)")
    for match in recipe.finditer(JUSTFILE):
        if "test-env-prologue" in match.group(2):
            names.add(match.group(1))
    return tuple(sorted(names))


TEST_RECIPES = derive_test_recipes()
KNOWN_TEST_RECIPES = ("test", "headless-agent-test", "core-plain-test", "nsh-test", "nsh-agent-handoff-test")


def variant_bodies(name):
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
    return "\n".join(line[4:] if line.startswith("    ") else line for line in body.splitlines()) + "\n"


class PassThroughTests(unittest.TestCase):
    def test_no_pass_through_name_is_read_by_the_app(self):
        """The inverted completeness scan: the app's own reads (crates/ and nsh/src, env::var/var_os,
        bare var(, option_env!, and identifiers resolved through same-file constants) must never name
        a pass-through variable — or emptying the environment would break the app, not protect it."""
        literal = re.compile(r'(?:env::var_os|env::var|var_os|var|option_env!)\s*[!\(]?\s*\(?\s*"([A-Z_][A-Z0-9_]+)"')
        ident = re.compile(r'(?:env::var_os|env::var|var_os|var)\s*\(\s*([A-Z_][A-Z0-9_]+)\s*\)')
        const = re.compile(r'const\s+([A-Z_][A-Z0-9_]+)\s*:\s*&str\s*=\s*"([A-Z_][A-Z0-9_]+)"')
        hits = {}
        sources = list((ROOT / "crates").rglob("*.rs")) + list((ROOT / "nsh" / "src").rglob("*.rs"))
        for rs in sources:
            if "/tests/" in str(rs) or rs.name.endswith("_test.rs"):
                continue  # test harnesses are not the app; the scan covers what shipping code reads
            try:
                text = rs.read_text(encoding="utf-8")
            except (UnicodeDecodeError, OSError):
                continue
            consts = dict((m.group(1), m.group(2)) for m in const.finditer(text))
            read_names = set(m.group(1) for m in literal.finditer(text))
            for m in ident.finditer(text):
                if m.group(1) in consts:
                    read_names.add(consts[m.group(1)])
            for name in read_names:
                if name in PASS or any(name.startswith(p) for p in PREFIXES):
                    hits.setdefault(name, str(rs))
        self.assertEqual({}, hits, "pass-through names the app itself reads — remove them from the list")

    def test_every_entry_is_a_real_env_shape(self):
        for name in PASS:
            self.assertRegex(name, r"^[A-Za-z][A-Za-z0-9_]*(\(x86\))?$")
        self.assertIn("PATH", PASS)

    def test_guard_names_are_unique_real_env_names(self):
        names = []
        for line in (ROOT / "scripts" / "test-guard-names.txt").read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if line and not line.startswith("#"):
                names.extend(line.split())
        self.assertEqual(len(names), len(set(names)), "a duplicate in the one guard list")
        for name in names:
            self.assertRegex(name, r"^[A-Z_][A-Z0-9_]*$", name)

    def test_the_issue_751_extra_names_are_skip_listed(self):
        names = set()
        for line in (ROOT / "scripts" / "test-guard-names.txt").read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if line and not line.startswith("#"):
                names.update(line.split())
        # These are skip-listed rather than pinned because tests must not inherit a caller's value,
        # and no single safe value exists for paths, host keys, validation or print overrides.
        for name in ("GPUI_AGENT_ALLOW_REMOTE", "NSH_DESKTOP_TEST_MODE", "BIR_SFTP_FOLDER",
                     "BIR_SFTP_HOST_KEY_SHA256", "BIR_SFTP_USER", "EBIR_RELAXED_VALIDATION",
                     "BIR_PRINT_OVERRIDES"):
            self.assertIn(name, names)


class RecipeShapeTests(unittest.TestCase):
    def test_the_known_test_recipes_survive_the_derivation(self):
        """The derivation never hard-codes, but the recipes the issue names must be in it: a renamed or
        restructured recipe fails here the day it happens, not when a guard goes missing."""
        for name in KNOWN_TEST_RECIPES:
            with self.subTest(recipe=name):
                self.assertIn(name, TEST_RECIPES, f"{name}: the justfile derivation lost a test recipe")

    def test_every_test_recipe_sources_the_shared_prologue_first(self):
        for name in TEST_RECIPES:
            bodies = variant_bodies(name)
            with self.subTest(recipe=name):
                self.assertTrue(bodies, f"{name}: no recipe body")
                for variant, body in bodies.items():
                    if variant == "windows" and name == "nsh-agent-handoff-test":
                        continue  # the windows variant is the asserted refusal below
                    prologue = ". ./scripts/test-env-prologue.ps1" if variant == "windows" else "source scripts/test-env-prologue.sh"
                    self.assertIn(prologue, body, f"{name}/{variant}: no shared prologue")
                    before = body[: body.index(prologue)]
                    self.assertNotIn("cargo ", before, f"{name}/{variant}: work happens before the prologue")

    def test_no_test_recipe_uses_the_old_deny_list_guard(self):
        for name in TEST_RECIPES:
            for variant, body in variant_bodies(name).items():
                with self.subTest(recipe=name, variant=variant):
                    self.assertNotIn("dotenv-skip-guard.sh", body)
                    self.assertNotIn("BIR_GUARD_KEEP", body)

    def test_the_handoff_windows_variant_is_the_asserted_refusal(self):
        bodies = variant_bodies("nsh-agent-handoff-test")
        self.assertIn("windows", bodies, "no windows variant: the planting test would fail on the Windows job")
        self.assertIn("bash-only", bodies["windows"])

    def test_core_plain_test_has_a_windows_variant(self):
        self.assertIn("windows", variant_bodies("core-plain-test"))

    def test_windows_test_recipes_check_the_exit_code_after_every_cargo_command(self):
        for name in TEST_RECIPES:
            bodies = variant_bodies(name)
            if "windows" not in bodies:
                continue
            lines = bodies["windows"].splitlines()
            for index, line in enumerate(lines):
                stripped = line.strip()
                if not re.match(r"^cargo (test|run|check|build|clippy)\b", stripped):
                    continue
                following = "\n".join(lines[index + 1: index + 4])
                with self.subTest(recipe=name, line=stripped):
                    self.assertTrue(
                        re.search(r"if \(\$LASTEXITCODE\)\s*\{\s*exit", following) or "$failed += " in following,
                        f"{name}: `{stripped}` has no real exit-code check")


class EmptiedEnvironmentTests(unittest.TestCase):
    """The real proof: the REAL test recipes' own bodies, run with every cargo/nsh command line
    replaced by a stand-in that prints its environment, in an environment controlled by the test.
    The visible names must be exactly the pass-through names plus what the recipe sets — nothing
    planted can survive, whether it is a known-dangerous name or not."""

    def bash(self):
        bash = script_bash()
        if bash is None:
            self.skipTest("no bash on this machine")
        return bash

    def stand_in_body(self, name, variant):
        bodies = variant_bodies(name)
        body = bodies.get(variant) or bodies.get("any")
        self.assertIsNotNone(body, f"{name}: no {variant} body")
        script = dedent(body)
        script = "\n".join(line for line in script.splitlines() if not line.strip().startswith("#!")) + "\n"
        script = script.replace("{{PYTHON}}", "python" if variant == "windows" else "python3")
        script = re.sub(r"\{\{[^}]*\}\}", "", script)
        probe = str(ROOT / "scripts" / "test_env_probe.py")
        out_lines = []
        replacements = 0
        pattern = (r"^(cargo (test|run)\b|bash nsh/agent/android-handoff\.test\.sh|nsh test\b)" if variant != "windows"
                   else r"^(cargo (test|run)\b|nsh test\b)")
        for line in script.splitlines():
            stripped = line.strip()
            if re.match(pattern, stripped):
                indent = line[: len(line) - len(line.lstrip())]
                out_lines.append(indent + f"python3 -I {probe}" if variant != "windows" else indent + f"python -I {probe}")
                replacements += 1
            else:
                out_lines.append(line)
        return "\n".join(out_lines) + "\n", replacements

    def test_the_real_recipes_show_exactly_passthrough_plus_recipe_sets(self):
        planted = {"BUWIZ_RELAY_SEND": "x", "DEVELOPER_MODE": "1", "BIR_LOG_DIR": "/tmp/x",
                   "BIR_GUARD_KEEP": "BUWIZ_RELAY_SEND", "SOMETHING_NEVER_HEARD_OF": "1",
                   "BIR_PRINT_BLESS_INVENTORY": "0", "GOOGLE_CLIENT_SECRET": "x", "HOME": "/invented"}
        # Do not seed this controlled run from the caller's exported names: a pass-through value can
        # itself be broken on a developer machine (for example TMPDIR in a repository .env pointing at
        # a missing folder made all three recipes fail before their first probe). Unix needs only the
        # fixed system utility path; Windows needs its real process-creation anchors. Everything else
        # is a deterministic pass-through representative, so the result judges the recipe text alone.
        if sys.platform == "win32":
            env = {"PATH": os.environ.get("PATH", os.defpath)}
            for boot in ("SystemRoot", "TEMP", "TMP", "PATHEXT", "COMSPEC"):
                if boot in os.environ:
                    env[boot] = os.environ[boot]
            env.setdefault("SystemRoot", r"C:\Windows")
        else:
            env = {"PATH": "/usr/bin:/bin", "TMPDIR": "/tmp"}
        env.update({
            "CARGO_HOME": "/guard-pass-through/cargo",
            "RUSTUP_HOME": "/guard-pass-through/rustup",
            "RUSTUP_TOOLCHAIN": "guard-toolchain",
            "CARGO_TARGET_DIR": "/guard-pass-through/target",
            "ANDROID_HOME": "/guard-pass-through/android-sdk",
            "ANDROID_SDK_ROOT": "/guard-pass-through/android-sdk",
            "ANDROID_NDK_HOME": "/guard-pass-through/android-ndk",
            "NSH_TOOLS": "/guard-pass-through/nsh-tools",
            "OPENSSL_GUARD_SEEDED": "1",
            "LC_GUARD_SEEDED": "1",
            "LANG": "C.UTF-8",
        })
        env.update(planted)
        allowed_extra = set(PINS) | {"HOME", "XDG_DATA_HOME", "BIR_TEST_REAL_HOME", "CARGO_HOME", "RUSTUP_HOME",
                                     "PWD", "SHLVL", "_", "OLDPWD", "CARGO_TARGET_DIR", "BIR_DOTENV_SKIP",
                         "USERPROFILE", "APPDATA", "LOCALAPPDATA"}
        # injected per-exec by the OS or the xcrun shims on macOS, never inheritable from .env because they
        # are already set on any machine that has them: not part of what the recipe inherits.
        os_injected = {"__CF_USER_TEXT_ENCODING", "SDKROOT", "CPATH", "LIBRARY_PATH", "MANPATH", "DEVELOPER_DIR"}
        windows = sys.platform == "win32"
        variant = "windows" if windows else "unix"
        for name in ("test", "headless-agent-test", "core-plain-test"):
            with self.subTest(recipe=name):
                script, replacements = self.stand_in_body(name, variant)
                if windows:
                    probe_file = Path(os.environ.get("TEMP", ".")) / "bir-guard-standin.ps1"
                    probe_file.write_text(script, encoding="utf-8")
                    try:
                        ran = subprocess.run(["pwsh", "-NoProfile", "-File", str(probe_file)], cwd=ROOT, env=env,
                                             capture_output=True, text=True, timeout=120)
                    finally:
                        probe_file.unlink(missing_ok=True)
                else:
                    ran = subprocess.run([self.bash(), "-c", script], cwd=ROOT, env=env,
                                         capture_output=True, text=True, timeout=120)
                self.assertEqual(ran.returncode, 0, f"{name}: {ran.stdout[-300:]} {ran.stderr[-300:]}")
                envs = re.findall(r"ENV-BEGIN\n(.*?)\nENV-END", ran.stdout, re.S)
                self.assertGreaterEqual(len(envs), replacements, f"{name}: stand-in ran {len(envs)} of {replacements}")
                for dump in envs:
                    visible = set(dump.split())
                    if windows:
                        # Windows environment names are case-insensitive and pwsh hands Python the
                        # machine casing (Path, not PATH): compare uppercase on both sides there.
                        visible = {n.upper() for n in visible}
                    pass_cmp = {n.upper() for n in PASS} if windows else set(PASS)
                    extra_cmp = {n.upper() for n in allowed_extra | os_injected} if windows else (allowed_extra | os_injected)
                    unexpected = visible - extra_cmp - pass_cmp - {"RUSTUP_TOOLCHAIN"}
                    unexpected = {n for n in unexpected if not any(n.startswith(p) for p in PREFIXES)}
                    self.assertEqual(set(), unexpected, f"{name}: names beyond pass-through + recipe sets: {unexpected}")
                    for pin in PINS:
                        self.assertIn(pin, visible, f"{name}: pin {pin} missing")


class WindowsRecipeEnvironmentTests(unittest.TestCase):
    """The Windows `test` recipe body, end to end with cargo as a stand-in. The two batch failures
    themselves are ordinary workspace Rust tests; compiling the workspace again inside this Python
    job repeats the Rust lane and dominates the script suite without adding guard coverage. What this
    case must prove is that those exact cargo invocations run under the recipe's emptied environment and safety pins."""

    FIRST = ["test", "--locked", "-p", "bir-core", "--lib",
             "a_logout_failure_is_tagged_instead_of_raw", "--", "--exact", "--nocapture"]
    SECOND = ["test", "--locked", "-p", "bir-app-api", "--lib",
              "every_reviewed_long_box_prints_whole_past_its_boxes", "--", "--exact", "--nocapture"]

    def test_the_two_batch_failure_invocations_run_under_the_recipe_environment(self):
        if sys.platform != "win32":
            self.skipTest("the windows recipe body runs on the Windows CI job")
        rust_sources = list((ROOT / "crates").rglob("*.rs"))
        for test_name in ("a_logout_failure_is_tagged_instead_of_raw",
                          "every_reviewed_long_box_prints_whole_past_its_boxes"):
            self.assertTrue(any("fn " + test_name in source.read_text(encoding="utf-8", errors="ignore")
                                for source in rust_sources),
                            "the workspace cargo command no longer contains the named regression test")
        bodies = variant_bodies("test")
        script = dedent(bodies["windows"])
        script = "\n".join(line for line in script.splitlines() if not line.strip().startswith("#!")) + "\n"
        script = script.replace("cargo test --locked --workspace",
            "cargo " + " ".join(self.FIRST) + "\n"
            "    if ($LASTEXITCODE) { exit $LASTEXITCODE }\n"
            "    cargo " + " ".join(self.SECOND))
        self.assertNotIn("cargo test --locked --workspace", script)
        planted = {"BUWIZ_RELAY_SEND": "x", "DEVELOPER_MODE": "1", "BIR_LOG_DIR": "/tmp/x",
                   "BIR_GUARD_KEEP": "BUWIZ_RELAY_SEND", "SOMETHING_NEVER_HEARD_OF": "1",
                   "EBIR_TEST_ENV": "0", "BIR_AUTH_BYPASS": "0", "BIR_SFTP_DRY_RUN": "0",
                   "BUWIZ_NO_KEYCHAIN": "0"}
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            bin_dir = directory / "bin"
            bin_dir.mkdir()
            stand_in = bin_dir / "cargo-stand-in.py"
            stand_in.write_text("\n".join([
                "import json, os, sys",
                "from pathlib import Path",
                "record = {'args': sys.argv[1:], 'env': dict(os.environ)}",
                "with open(Path(__file__).with_name('cargo-log.jsonl'), 'a', encoding='utf-8') as handle:",
                "    handle.write(json.dumps(record, sort_keys=True) + chr(10))",
                "if Path(__file__).with_name('fail-first').exists() and 'bir-core' in sys.argv:",
                "    raise SystemExit(3)",
            ]) + "\n", encoding="utf-8")
            (bin_dir / "cargo.cmd").write_text(
                '@echo off\r\n"' + sys.executable + '" "%~dp0cargo-stand-in.py" %*\r\nexit /b %ERRORLEVEL%\r\n',
                encoding="utf-8")
            probe = directory / "recipe.ps1"
            probe.write_text(script, encoding="utf-8")
            env = dict(os.environ)
            env["PATH"] = str(bin_dir) + os.pathsep + env.get("PATH", "")
            env.update(planted)
            ran = subprocess.run(["pwsh", "-NoProfile", "-File", str(probe)], cwd=ROOT, env=env,
                                 capture_output=True, text=True, timeout=120)
            self.assertEqual(ran.returncode, 0, ran.stdout[-1000:] + ran.stderr[-1000:])
            log = bin_dir / "cargo-log.jsonl"
            entries = [json.loads(line) for line in log.read_text(encoding="utf-8").splitlines()] if log.exists() else []
            log.write_text("", encoding="utf-8")
            (bin_dir / "fail-first").write_text("1", encoding="utf-8")
            failed = subprocess.run(["pwsh", "-NoProfile", "-File", str(probe)], cwd=ROOT, env=env,
                                    capture_output=True, text=True, timeout=120)
            failed_entries = [json.loads(line) for line in log.read_text(encoding="utf-8").splitlines()]
        self.assertNotEqual(failed.returncode, 0, "the first failing cargo invocation must fail the recipe")
        self.assertEqual([entry["args"] for entry in failed_entries], [self.FIRST],
                         "the first failure did not stop before the second cargo invocation")
        self.assertEqual([entry["args"] for entry in entries], [self.FIRST, self.SECOND],
                         "the recipe did not run exactly the two narrowed cargo invocations")
        for entry in entries:
            visible = entry["env"]
            for pin in PINS:
                self.assertEqual(visible.get(pin), "1", pin + " was not pinned by the recipe")
            for name in planted:
                if name not in PINS:
                    self.assertNotIn(name, visible, name + " reached cargo")


if __name__ == "__main__":
    unittest.main()


class GuardExecutionTests(unittest.TestCase):
    """The behavioural proof the rewrite lost: the guard script and the two prologues are EXECUTED in a
    clean shell with the dangerous names planted — BIR_SFTP_LIVE=1, BUWIZ_RELAY_SEND=1, a host of others,
    and the four pins themselves set to 0 — and must leave every planted name gone and every pin at 1.
    String pins alone never prove the unsetting loop runs."""

    PLANTED = (
        "BIR_SFTP_LIVE", "BUWIZ_RELAY_SEND", "BIR_PRINT_OVERRIDES", "EBIR_RELAXED_VALIDATION",
        "NSH_DESKTOP_TEST_MODE", "GPUI_AGENT_ALLOW_REMOTE", "GOOGLE_CLIENT_SECRET", "BUWIZ_ACCOUNT_URL",
    )

    def sh_path(self, path):
        """A path bash can source on every system: Windows backslashes are path separators for bash
        only as escapes, so they become forward slashes, and the result is single-quoted against spaces."""
        return "'" + str(path).replace("\\", "/") + "'"


    def bash(self):
        bash = script_bash()
        if bash is None:
            self.skipTest("no bash on this machine")
        return bash

    def run_clean_shell(self, lines, shell=None, expect_failure=False):
        """`lines` in a shell whose only inherited variables are PATH and HOME: anything the script
        leaves visible is its own doing, and anything planted is planted by the test itself."""
        shell = shell or self.bash()
        script = "set -e; " + "; ".join(lines)
        answer = subprocess.run(
            [shell, "-c", script],
            capture_output=True, text=True, timeout=60,
            env={"PATH": os.environ.get("PATH", "/usr/bin:/bin"), "HOME": os.environ.get("HOME", "/tmp")},
        )
        if expect_failure:
            return answer, {}
        self.assertEqual(answer.returncode, 0, f"shell failed: {answer.stderr[-500:]}")
        out = {}
        for line in answer.stdout.splitlines():
            if "=" in line:
                key, _, value = line.partition("=")
                out[key] = value
        return out

    def test_the_guard_script_removes_every_planted_name_and_forces_the_pins(self):
        plants = "; ".join(f"export {name}=1" for name in self.PLANTED)
        pins_off = "; ".join(f"export {pin}=0" for pin in PINS)
        probes = "; ".join(
            f'echo "{name}=${{{name}+still-there}}"' for name in self.PLANTED + PINS)
        lines = [
            plants, pins_off,
            "export BIR_DOTENV_SKIP=CALLER_OWNED_NAME",
            "source " + self.sh_path(ROOT / 'scripts' / 'dotenv-skip-guard.sh'),
            probes.replace("echo", "echo", 1),
            'echo "SKIP=$BIR_DOTENV_SKIP"',
            'echo "KEEP=${BIR_GUARD_KEEP+still-there}"',
        ]
        # one statement per line: the probe string built above is a ;-joined list already
        script_lines = [plants, pins_off, "export BIR_DOTENV_SKIP=CALLER_OWNED_NAME",
                        "source " + self.sh_path(ROOT / "scripts" / "dotenv-skip-guard.sh")]
        for name in self.PLANTED:
            script_lines.append(f'echo "{name}=${{{name}+still-there}}"')
        for pin in PINS:
            script_lines.append(f'echo "{pin}=${pin}"')
        script_lines.append('echo "SKIP=$BIR_DOTENV_SKIP"')
        script_lines.append('echo "KEEPOUT=${BIR_GUARD_KEEP+still-there}"')
        out = self.run_clean_shell(script_lines)
        for name in self.PLANTED:
            self.assertEqual(out.get(name), "", f"{name}: the guard left it set")
        for pin in PINS:
            self.assertEqual(out.get(pin), "1", f"{pin}: the guard did not force it back to 1")
        skip = out.get("SKIP", "")
        for name in self.PLANTED:
            self.assertIn(name, skip, f"{name}: missing from BIR_DOTENV_SKIP")
        self.assertIn("CALLER_OWNED_NAME", skip, "a caller's own skip names are kept")
        self.assertEqual(out.get("KEEPOUT"), "", "BIR_GUARD_KEEP is cleaned up after the source")


    def test_a_missing_guard_file_fails_the_shell_positive_control(self):
        """The control for the quoting: if the source lines could not fail, the execution tests would
        pass for the wrong reason — bash would report 'no such file', the echoes would still exit 0,
        and the planted values would only LOOK removed. A missing file must fail loudly."""
        lines = ["source " + self.sh_path(ROOT / "scripts" / "no-such-guard-file.sh"),
                 'echo "SHOULD_NOT_PRINT=1"']
        answer, _ = self.run_clean_shell(lines, expect_failure=True)
        self.assertNotEqual(answer.returncode, 0,
                            "sourcing a missing file must fail the shell — otherwise the execution tests prove nothing")
        self.assertNotIn("SHOULD_NOT_PRINT", answer.stdout)

    def test_the_guard_keep_carve_out_leaves_a_recipes_own_name(self):
        lines = [
            "export BIR_DATABASE_PATH=/invented/scratch.db",
            "export BIR_GUARD_KEEP=BIR_DATABASE_PATH",
            "source " + self.sh_path(ROOT / 'scripts' / 'dotenv-skip-guard.sh'),
            'echo "DBPATH=${BIR_DATABASE_PATH+still-there}"',
        ]
        out = self.run_clean_shell(lines)
        self.assertEqual(out.get("DBPATH"), "still-there",
                         "a name in BIR_GUARD_KEEP must survive the guard")

    def test_the_unix_prologue_empties_even_never_listed_names(self):
        plants = "; ".join(f"export {name}=1" for name in self.PLANTED)
        lines = [
            plants,
            "export SOMETHING_NEVER_HEARD_OF=1; export EBIR_TEST_ENV=0; export BIR_SFTP_DRY_RUN=0",
            "source " + self.sh_path(ROOT / 'scripts' / 'test-env-prologue.sh'),
            'echo "UNLISTED=${SOMETHING_NEVER_HEARD_OF+still-there}"',
            'echo "LIVE=${BIR_SFTP_LIVE+still-there}"',
            'echo "EBIR=$EBIR_TEST_ENV"',
            'echo "DRY=$BIR_SFTP_DRY_RUN"',
            'echo "HOME_IS=$HOME"',
            'echo "REALHOME=${BIR_TEST_REAL_HOME+set}"',
        ]
        out = self.run_clean_shell(lines)
        self.assertEqual(out.get("UNLISTED"), "", "an unlisted planted name survived the emptying")
        self.assertEqual(out.get("LIVE"), "", "BIR_SFTP_LIVE survived the emptying")
        self.assertEqual(out.get("EBIR"), "1")
        self.assertEqual(out.get("DRY"), "1")
        self.assertNotEqual(out.get("HOME_IS", ""), os.environ.get("HOME", ""),
                            "the prologue must point HOME at a fresh temporary folder")
        self.assertEqual(out.get("REALHOME"), "set", "BIR_TEST_REAL_HOME keeps the real home")

    def test_the_windows_prologue_empties_and_pins_when_pwsh_is_present(self):
        pwsh = shutil.which("pwsh") or shutil.which("powershell")
        if pwsh is None:
            self.skipTest("no pwsh on this machine")
        planted = "; ".join(f"$env:{name} = '1'" for name in self.PLANTED)
        script = (
            f"{planted}; $env:EBIR_TEST_ENV = '0'; $env:SOMETHING_NEVER_HEARD_OF = '1'; "
            f". '{ROOT / 'scripts' / 'test-env-prologue.ps1'}'; "
            "Write-Output ('UNLISTED=' + [bool]$env:SOMETHING_NEVER_HEARD_OF); "
            "Write-Output ('LIVE=' + [bool]$env:BIR_SFTP_LIVE); "
            "Write-Output ('EBIR=' + $env:EBIR_TEST_ENV); "
            "Write-Output ('DRY=' + $env:BIR_SFTP_DRY_RUN)"
        )
        answer = subprocess.run(
            [pwsh, "-NoProfile", "-Command", script],
            capture_output=True, text=True, timeout=60,
            env={"PATH": os.environ.get("PATH", "/usr/bin:/bin"), "HOME": os.environ.get("HOME", "/tmp")},
        )
        self.assertEqual(answer.returncode, 0, f"pwsh failed: {answer.stderr[-500:]}")
        out = dict(line.split("=", 1) for line in answer.stdout.strip().splitlines() if "=" in line)
        self.assertEqual(out.get("UNLISTED"), "False")
        self.assertEqual(out.get("LIVE"), "False")
        self.assertEqual(out.get("EBIR"), "1")
        self.assertEqual(out.get("DRY"), "1")


class NshShotsDatabaseTests(unittest.TestCase):
    """nsh-shots honours the caller's scratch BIR_DATABASE_PATH: the recipe captures it before the guard
    (which removes the name whether a person or a .env set it), validates it through _nsh-db-guard, and
    only then re-exports the validated path — a silent drop is impossible, and a protected path is still
    refused before any window opens."""

    def body(self):
        match = re.search(r"(?m)^nsh-shots [^\n]*\n((?:    .*\n|\n)+)", JUSTFILE)
        self.assertIsNotNone(match, "no nsh-shots recipe")
        return match.group(1)

    def test_the_caller_value_is_captured_before_the_guard_and_revalidated(self):
        body = self.body()
        capture = body.find('_caller_db="${BIR_DATABASE_PATH:-}"')
        source = body.find("source scripts/dotenv-skip-guard.sh")
        guard = body.find('_nsh-db-guard "$_caller_db"')
        reexport = body.find('export BIR_DATABASE_PATH="$_caller_db"')
        self.assertTrue(0 <= capture < source < guard < reexport,
                        "capture -> guard source -> validation -> re-export order broken")
        self.assertNotIn('_nsh-db-guard "${BIR_DATABASE_PATH:-}"', body,
                         "the post-guard read would always be empty — the silent drop")

