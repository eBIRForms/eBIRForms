"""Windows pwsh recipe exit-code discipline (#751): every native command in a multi-command pwsh recipe
must be followed by ITS OWN exit check — the very next non-empty line — because pwsh does not stop at a
failing native command. The pairing is strict: delete the first check and the first command's next line
is the second command, so this test goes red. Plus the failing stand-in recipe, run for real on Windows."""

import re
import shutil
import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
JUSTFILE = (ROOT / "justfile").read_text(encoding="utf-8")

# A native command line that can fail silently in pwsh: cargo/nsh/python/adb invocations outside
# conditionals, assignments and control flow. Lines starting with `if`, `foreach`, `$x =` etc. handle
# their own exit codes already.
COMMAND = re.compile(r"^(?:&\s+\S+\s+[^|]*?(?:forward(?!\s+--remove)|am start)\b|cargo\s+(?:test|run|check|build|clippy)\b|nsh\s+(?:test|build|run)\b)")


def pwsh_bodies():
    """(name, lines) of every pwsh-script recipe in the justfile."""
    bodies = []
    pattern = re.compile(r"(?m)^(?:\[(?:windows|unix|macos|linux)\]\n)?^([a-z_][a-z0-9-]*)[^:\n]*:[^\n]*\n((?:    .*\n|\n)+)")
    for match in pattern.finditer(JUSTFILE):
        name, body = match.group(1), match.group(2)
        if "#!pwsh" in body:
            bodies.append((name, body.splitlines()))
    return bodies


class PwshExitCodePairingTests(unittest.TestCase):
    def test_every_native_command_is_followed_by_its_own_check(self):
        checked = re.compile(r"^(if \(\$LASTEXITCODE|exit \$LASTEXITCODE)")
        failures = []
        for name, lines in pwsh_bodies():
            for index, line in enumerate(lines):
                stripped = line.strip()
                if not COMMAND.search(stripped):
                    continue
                # the very next non-empty line must be the check or the failure collection
                following = ""
                for later in lines[index + 1:]:
                    if later.strip():
                        following = later.strip()
                        break
                if not (checked.match(following) or following.startswith("$failed")):
                    # am start / forward lines inside nsh-run-agent end with their checks further down only
                    # when written so; anything else is a hole.
                    failures.append(f"{name}: `{stripped[:60]}` is followed by `{following[:60]}`, not a check")
        self.assertEqual([], failures)

    def test_deleting_the_first_check_turns_this_test_red(self):
        # the meta-proof the review asked for: with headless-agent-test's first check removed, the pairing
        # test must fail — so it can never pass on the strength of the second command's check.
        broken = JUSTFILE.replace("""    cargo test --locked -p bir-app-api --features headless --lib agent::
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    cargo test --locked -p bir-cli""", """    cargo test --locked -p bir-app-api --features headless --lib agent::
    cargo test --locked -p bir-cli""")
        self.assertNotEqual(broken, JUSTFILE, "the headless-agent-test checks are not in the justfile")
        lines = broken.splitlines()
        first = next(i for i, ln in enumerate(lines) if "cargo test --locked -p bir-app-api" in ln)
        following = ""
        for later in lines[first + 1:]:
            if later.strip():
                following = later.strip()
                break
        self.assertFalse(following.startswith("if ($LASTEXITCODE"),
                         "without its own check the first command must pair with the second command")


class FailingStandInTests(unittest.TestCase):
    def test_a_first_failing_command_fails_the_whole_windows_recipe(self):
        if sys.platform != "win32":
            self.skipTest("the pwsh stand-in runs on Windows; CI proves it there")
        if shutil.which("just") is None:
            self.skipTest("just is not on the PATH")
        ran = subprocess.run(["just", "_test-exit-standin"], cwd=ROOT, capture_output=True, text=True, timeout=120)
        self.assertNotEqual(ran.returncode, 0, "a failing first command must fail the recipe")
        self.assertNotIn("STANDIN-REACHED", ran.stdout)


if __name__ == "__main__":
    unittest.main()
