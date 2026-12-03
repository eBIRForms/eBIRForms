"""The test-guard design, end to end: test recipes run in an EMPTIED environment — everything not on
scripts/test-env-passthrough.txt is removed — so nothing in a developer's .env can reach a test
process, listed or not (#751). These tests prove: the pass-through list holds no name the app's own
code reads (scanning crates/ and nsh/src, including names read through constants); every test recipe
sources the shared prologue before anything else; and the REAL recipes, run with a stand-in for their
cargo/nsh commands, see exactly the pass-through names plus what the recipe itself sets — no more."""

import os
import re
import shutil
import subprocess
import sys
import unittest
from pathlib import Path

from shell_util import script_bash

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
        # Seed exactly what the pass-through contract promises: the pass-through names the launching
        # machine actually has (on Windows that is SystemRoot, TEMP, PATHEXT — the child cannot start
        # or make a temp folder without them), never anything else, plus the planted leak attempts.
        env = {}
        for name, value in os.environ.items():
            if name in PASS or any(name.startswith(prefix) for prefix in PREFIXES):
                env[name] = value
        if sys.platform == "win32":
            env.setdefault("SystemRoot", os.environ.get("SystemRoot", r"C:\Windows"))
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
    """The two batch failures run under the recipe's own environment: the Windows `test` recipe body,
    its cargo invocation narrowed to exactly those two tests. CI runs cargo directly, so this case is
    what actually exercises the emptied environment end to end on the Windows job."""

    def test_the_two_batch_failures_pass_under_the_recipe_environment(self):
        if sys.platform != "win32":
            self.skipTest("the windows recipe body runs on the Windows CI job")
        bodies = variant_bodies("test")
        script = dedent(bodies["windows"])
        script = "\n".join(line for line in script.splitlines() if not line.strip().startswith("#!")) + "\n"
        script = script.replace("cargo test --locked --workspace",
            "cargo test --locked -p bir-core --lib a_logout_failure_is_tagged_instead_of_raw -- --exact --nocapture\n"
            "    if ($LASTEXITCODE) { exit $LASTEXITCODE }\n"
            "    cargo test --locked -p bir-app-api --lib every_reviewed_long_box_prints_whole_past_its_boxes -- --exact --nocapture")
        probe = Path(os.environ.get("TEMP", ".")) / "bir-recipe-env-test.ps1"
        probe.write_text(script, encoding="utf-8")
        log = Path(os.environ.get("TEMP", ".")) / "bir-recipe-env-test.log"
        try:
            with open(log, "w", encoding="utf-8", errors="replace") as handle:
                ran = subprocess.run(["pwsh", "-NoProfile", "-File", str(probe)], cwd=ROOT,
                                     stdout=handle, stderr=subprocess.STDOUT, timeout=2400)
            tail = log.read_text(encoding="utf-8", errors="replace")[-1500:] if log.exists() else ""
        finally:
            probe.unlink(missing_ok=True)
        self.assertEqual(ran.returncode, 0, tail)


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

    def bash(self):
        bash = script_bash()
        if bash is None:
            self.skipTest("no bash on this machine")
        return bash

    def run_clean_shell(self, lines, shell=None):
        """`lines` in a shell whose only inherited variables are PATH and HOME: anything the script
        leaves visible is its own doing, and anything planted is planted by the test itself."""
        shell = shell or self.bash()
        script = "; ".join(lines)
        answer = subprocess.run(
            [shell, "-c", script],
            capture_output=True, text=True, timeout=60,
            env={"PATH": os.environ.get("PATH", "/usr/bin:/bin"), "HOME": os.environ.get("HOME", "/tmp")},
        )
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
            f"source {ROOT / 'scripts' / 'dotenv-skip-guard.sh'}",
            probes.replace("echo", "echo", 1),
            'echo "SKIP=$BIR_DOTENV_SKIP"',
            'echo "KEEP=${BIR_GUARD_KEEP+still-there}"',
        ]
        # one statement per line: the probe string built above is a ;-joined list already
        script_lines = [plants, pins_off, "export BIR_DOTENV_SKIP=CALLER_OWNED_NAME",
                        f"source {ROOT / 'scripts' / 'dotenv-skip-guard.sh'}"]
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

    def test_the_guard_keep_carve_out_leaves_a_recipes_own_name(self):
        lines = [
            "export BIR_DATABASE_PATH=/invented/scratch.db",
            "export BIR_GUARD_KEEP=BIR_DATABASE_PATH",
            f"source {ROOT / 'scripts' / 'dotenv-skip-guard.sh'}",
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
            f"source {ROOT / 'scripts' / 'test-env-prologue.sh'}",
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

