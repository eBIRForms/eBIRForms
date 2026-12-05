"""nsh/agent/android-handoff.sh regression checks that do not need a device."""
import os
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "nsh" / "agent" / "android-handoff.sh"


class AndroidHandoffTest(unittest.TestCase):
    def test_the_window_token_is_written_for_each_launch_not_rewritten_every_poll(self):
        text = SCRIPT.read_text(encoding="utf-8")
        self.assertEqual(text.count("cat > files/gpui-agent-token.new"), 1)
        self.assertEqual(text.count('write_window_token "$adb" "$serial"'), 2)
        self.assertNotIn('while kill -0 "$launcher"', text)

    @unittest.skipIf(os.name == "nt", "the handoff shell suite needs a POSIX bash, not Windows WSL")
    def test_the_no_device_handoff_suite_passes(self):
        done = subprocess.run(["bash", str(ROOT / "nsh" / "agent" / "android-handoff.test.sh")], cwd=ROOT,
                              stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=30)
        self.assertEqual(done.returncode, 0, done.stdout[-2000:])


if __name__ == "__main__":
    unittest.main()
