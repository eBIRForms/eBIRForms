"""nsh/agent/ios-handoff.sh: the token hand-off's time budget is wall-clock seconds."""

import os
import shutil
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "nsh/agent/ios-handoff.sh"


def bash_executable():
    if os.name == "nt":
        roots = [os.environ.get("ProgramFiles"), os.environ.get("ProgramFiles(x86)")]
        for root in filter(None, roots):
            candidate = Path(root) / "Git/usr/bin/bash.exe"
            if candidate.exists():
                return str(candidate)
    found = shutil.which("bash")
    if found:
        return found
    raise unittest.SkipTest("bash is required to exercise the bash hand-off script")


class IosHandoffBudgetTests(unittest.TestCase):
    def elapsed_without_container(self, probe_seconds, sleep_seconds, pause, wait_seconds=None):
        """Run the hand-off with a fake clock; xcrun and sleep consume clock time without real waiting."""
        bash = bash_executable()
        with tempfile.TemporaryDirectory() as tmp_name:
            tmp = Path(tmp_name)
            shutil.copy(SCRIPT, tmp / "ios-handoff.sh")

            def executable(name, text):
                path = tmp / name
                path.write_text(text, encoding="utf-8")
                path.chmod(path.stat().st_mode | stat.S_IEXEC)

            executable("tick", """#!/bin/sh
now=0
[ -f ./clock ] && now=$(cat ./clock)
now=$((now + $1))
printf %s "$now" > ./clock
""")
            executable("date", """#!/bin/sh
if [ -f ./clock ]; then cat ./clock; else echo 0; fi
""")
            executable("xcrun", f"""#!/bin/sh
sh ./tick {probe_seconds} >/dev/null
exit 1
""")
            executable("sleep", f"""#!/bin/sh
sh ./tick {sleep_seconds} >/dev/null
exit 0
""")
            executable("launcher", """#!/bin/sh
if [ -x /usr/bin/sleep ]; then /usr/bin/sleep 30; else /bin/sleep 30; fi
""")

            env = {name: value for name, value in os.environ.items() if not name.startswith("NSH_AGENT_TOKEN_")}
            env.update({
                "PATH": ".:/usr/bin:/bin",
                "GPUI_AGENT_TOKEN": "token",
                "NSH_AGENT_TOKEN_PAUSE": pause,
            })
            if wait_seconds is not None:
                env["NSH_AGENT_TOKEN_WAIT_SECONDS"] = wait_seconds
            inner = (
                "./launcher >/dev/null 2>&1 & launcher=$!; "
                "bash ./ios-handoff.sh token \"$launcher\"; rc=$?; "
                "kill \"$launcher\" 2>/dev/null; exit $rc"
            )
            result = subprocess.run([bash, "-c", inner], cwd=tmp, env=env,
                                    text=True, capture_output=True, timeout=10)
            self.assertNotEqual(result.returncode, 0, result.stderr)
            self.assertIn("token was not stored", result.stderr)
            return int((tmp / "clock").read_text())

    def test_the_default_budget_is_900_wall_clock_seconds(self):
        # Each pass spends 400 probe seconds and 500 sleep seconds on the stubbed clock.
        self.assertEqual(self.elapsed_without_container(400, 500, "0.5"), 900)

    def test_probe_time_counts_toward_the_budget(self):
        # At ten seconds the first pass ends at eleven; a loop-count budget wrongly takes a second probe.
        self.assertEqual(self.elapsed_without_container(6, 5, "5", "10"), 11)


if __name__ == "__main__":
    unittest.main()
