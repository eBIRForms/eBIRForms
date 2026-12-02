"""Behavioural tests: a recipe's own environment setup, run in a child shell with a planted .env already loaded
the way `just` (set dotenv-load) loads it, keeps the planted values out of the child and exports BIR_DOTENV_SKIP,
so the app's own .env read cannot put a removed key back. Invented placeholder values only."""

import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

from shell_util import script_bash

ROOT = Path(__file__).resolve().parent.parent.parent

def guarded_recipes():
    """Every justfile recipe whose body sources the shared dotenv guard, derived from the justfile itself
    so a new guarded recipe is tested here without being added to a list by hand."""
    text = (ROOT / "justfile").read_text(encoding="utf-8")
    guarded = []
    for match in re.finditer(r"(?m)^([a-z][a-z0-9-]*)[^:\n]*:[^\n]*\n((?:    .*\n|\n)+)", text):
        name, body = match.group(1), match.group(2)
        if "source scripts/dotenv-skip-guard.sh" in body:
            guarded.append(name)
    return sorted(set(guarded))


# Every test or app launch the repository .env must never reach unguarded. `test` and `headless-agent-test`
# run cargo test directly with `set dotenv-load` applying to them, so they must guard like the others (#751).
MUST_GUARD = ("core-plain-test", "nsh-test", "nsh-run", "nsh-run-agent", "nsh-agent-check", "nsh-shots",
              "test", "headless-agent-test")
RECIPES = tuple(guarded_recipes())
SHARED_NAMES = ("BUWIZ_NO_KEYCHAIN", "EBIR_TEST_ENV", "BIR_AUTH_BYPASS", "BIR_SFTP_DRY_RUN",
                "GPUI_AGENT", "GPUI_AGENT_TOKEN", "GPUI_AGENT_ADDR", "BIR_DATABASE_PATH",
                "BIR_SFTP_LIVE", "BIR_SFTP_HOST", "BIR_SFTP_PORT", "BIR_SFTP_USERNAME",
                "BIR_SFTP_PASSWORD", "BIR_SFTP_ACCEPT_ANY_HOST_KEY", "BIR_RELAY_URL",
                "BUWIZ_RELAY_SEND", "BUWIZ_SERVER_URL", "BUWIZ_ACCOUNT_URL",
                "GPUI_AGENT_ALLOW_REMOTE", "NSH_DESKTOP_TEST_MODE", "EBIR_RELAXED_VALIDATION",
                "BIR_PRINT_OVERRIDES")
PLANTED = ("BIR_SFTP_LIVE", "BIR_DATABASE_PATH")
PLANTED_VALUE = "invented-not-a-real-value"


def recipe_body(name):
    """The unix recipe's shell body, from after its shebang line to the dotenv guard source line (inclusive)."""
    text = (ROOT / "justfile").read_text(encoding="utf-8")
    for match in re.finditer(r"(?m)^" + re.escape(name) + r"[ :].*$", text):
        body = text[match.end():]
        end = body.find("\n    source scripts/dotenv-skip-guard.sh")
        if end == -1:
            continue
        body = body[: end + len("\n    source scripts/dotenv-skip-guard.sh")]
        lines = body.splitlines()
        shebang = next((i for i, line in enumerate(lines) if line.strip().startswith("#!")), None)
        if shebang is None or ("bash" not in lines[shebang] and "sh" not in lines[shebang]):
            continue
        script = "\n".join(line[4:] if line.startswith("    ") else line for line in lines[shebang + 1:])
        script = script.replace("{{quote(db)}}", "\'\'")
        for hole in ("{{db}}", "{{args}}", "{{name}}"):
            script = script.replace(hole, "")
        script = script.replace("{{target}}", "macos").replace("{{just_executable()}}", "just")
        return script
    raise AssertionError(f"no unix body of {name} sources the guard")


class DotenvGuardRecipeTests(unittest.TestCase):
    def bash(self):
        bash = script_bash()
        if bash is None:
            self.skipTest("no bash: on Windows only Git Bash can run these fragments, and none was found")
        return bash

    def run_recipe_setup(self, name):
        with tempfile.TemporaryDirectory() as folder:
            planted = Path(folder) / ".env"
            planted.write_bytes("".join(f"{key}={PLANTED_VALUE}\n" for key in PLANTED).encode("utf-8"))
            # `just` loads the planted .env into the recipe's environment before the first line runs.
            env = dict(os.environ)
            for key in PLANTED:
                env[key] = PLANTED_VALUE
            env["GPUI_AGENT_TOKEN"] = "invented-not-a-real-token"
            env.pop("BIR_DOTENV_SKIP", None)
            probe = "\n".join(
                f'if [ "${{{key}:-}}" = "{PLANTED_VALUE}" ]; then echo "PLANTED-SURVIVES {key}"; '
                f'elif [ -n "${{{key}:-}}" ]; then echo "VALUE {key}=other"; fi'
                for key in PLANTED
            )
            script = recipe_body(name) + "\n" + probe + '\necho "SKIP=$BIR_DOTENV_SKIP"\nexit 0\n'
            return subprocess.run([self.bash(), "-c", script], cwd=ROOT, env=env,
                                  capture_output=True, text=True, timeout=60)

    def test_every_recipe_that_must_be_guarded_is_derived(self):
        for name in MUST_GUARD:
            with self.subTest(recipe=name):
                self.assertIn(name, RECIPES,
                              f"{name} does not source scripts/dotenv-skip-guard.sh (derived from the justfile)")

    def test_every_guarded_recipe_sources_the_shared_list(self):
        for name in RECIPES:
            with self.subTest(recipe=name):
                self.assertIn("source scripts/dotenv-skip-guard.sh", recipe_body(name))

    def test_no_planted_value_survives_and_the_skip_list_is_complete(self):
        for name in RECIPES:
            with self.subTest(recipe=name):
                ran = self.run_recipe_setup(name)
                self.assertEqual(ran.returncode, 0, f"{name}: {ran.stderr[-400:]}")
                # A recipe that unsets a planted key (or repins the database to its own scratch path) never
                # passes the planted value on; nsh-shots alone forwards BIR_DATABASE_PATH for its own db guard.
                if name == "nsh-shots":
                    self.assertNotIn("PLANTED-SURVIVES BIR_SFTP_LIVE", ran.stdout, f"{name}: {ran.stdout}")
                else:
                    self.assertNotIn("PLANTED-SURVIVES", ran.stdout, f"{name}: {ran.stdout}")
                # BIR_SFTP_LIVE is removed, never repinned, in every one of these recipes.
                self.assertNotIn("VALUE BIR_SFTP_LIVE=other", ran.stdout, f"{name}: {ran.stdout}")
                skip = ""
                for line in ran.stdout.splitlines():
                    if line.startswith("SKIP="):
                        skip = line[len("SKIP="):]
                names = re.split(r"[,\s]+", skip)
                for wanted in SHARED_NAMES:
                    self.assertIn(wanted, names, f"{name}: {wanted} missing from BIR_DOTENV_SKIP")

    def test_the_shared_list_keeps_a_callers_own_names(self):
        script = ("BIR_DOTENV_SKIP=SENTINEL_CALLER_KEY\n"
                  "source scripts/dotenv-skip-guard.sh\n"
                  'echo "SKIP=$BIR_DOTENV_SKIP"\n')
        ran = subprocess.run([self.bash(), "-c", script], cwd=ROOT, capture_output=True, text=True, timeout=30)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        self.assertIn("SENTINEL_CALLER_KEY", ran.stdout)
        self.assertIn("BIR_SFTP_LIVE", ran.stdout)

    def test_in_each_recipe_the_guard_follows_the_unsets(self):
        for name in RECIPES:
            with self.subTest(recipe=name):
                script = recipe_body(name)
                before = script[: script.index("source scripts/dotenv-skip-guard.sh")]
                self.assertIn("unset BIR_SFTP_LIVE", before)


if __name__ == "__main__":
    unittest.main()
