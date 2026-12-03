"""Fail unless the nsh command on PATH is built from the pinned kit line."""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import kit_pins


def main() -> int:
    pin = kit_pins.read_pins()["kit_ref"]
    command = sys.argv[1] if len(sys.argv) > 1 else "nsh"
    try:
        result = subprocess.run([command, "--version"], text=True, capture_output=True, timeout=20)
    except (OSError, subprocess.TimeoutExpired) as error:
        print(f"nsh pin check: {command} --version did not answer: {error}", file=sys.stderr)
        return 1
    output = (result.stdout + result.stderr).strip()
    if result.returncode != 0:
        print(f"nsh pin check: {command} --version failed: {output}", file=sys.stderr)
        return result.returncode or 1
    match = re.search(r"\(([0-9a-f]{7,40})\)", output)
    if not match or not pin.startswith(match.group(1)):
        print(f"nsh pin check: {output or 'no version output'} is not the pinned kit {pin}", file=sys.stderr)
        return 1
    print(f"nsh pin check: {output} matches {pin}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
