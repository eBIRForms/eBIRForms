#!/usr/bin/env python3
"""Run the App Store screenshot suite, then collect and validate opaque listing PNGs."""

import os
import subprocess
import sys
import time
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
APPLE_TARGETS = {"ios", "macos"}


def explicit_out(args):
    for index, arg in enumerate(args):
        if arg == "--out" and index + 1 < len(args):
            path = Path(args[index + 1]).expanduser()
        elif arg.startswith("--out="):
            path = Path(arg.split("=", 1)[1]).expanduser()
        else:
            continue
        return path if path.is_absolute() else ROOT / path
    return None


def default_out(target):
    stamp = time.strftime("%Y%m%d-%H%M%S")
    return Path.home() / "BuwizNsh" / "evidence" / "e2e" / f"{target}-{stamp}-apple-{os.getpid()}"


def e2e_command(target, args, out):
    command = [sys.executable, str(ROOT / "scripts" / "e2e"), target, "store-shots-apple", "--accounts", "mock"]
    command.extend(args)
    if explicit_out(args) is None:
        command.extend(["--out", str(out)])
    return command


def main(argv=None):
    args = list(sys.argv[1:] if argv is None else argv)
    if not args:
        print("usage: store_shots_apple_run.py <target> [e2e options]", file=sys.stderr)
        return 2
    target, rest = args[0], args[1:]
    out = explicit_out(rest) or default_out(target)
    code = subprocess.call(e2e_command(target, rest, out), cwd=ROOT)
    if code:
        return code
    if target not in APPLE_TARGETS:
        return 0
    collected = out / "apple-store"
    collect = subprocess.call([
        sys.executable, str(ROOT / "scripts" / "store_shots_apple_collect.py"), str(out), str(collected)
    ], cwd=ROOT)
    if collect:
        return collect
    check = subprocess.call([
        sys.executable, str(ROOT / "scripts" / "store_shots_apple_check.py"), str(collected)
    ], cwd=ROOT)
    if check:
        return check
    print(f"apple-store: {collected}")
    return 0


class StoreShotsAppleRunTests(unittest.TestCase):
    # An absolute path on every system: "/tmp/one" has no drive on Windows, so it is relative there.
    ABSOLUTE = Path(ROOT.anchor) / "tmp"

    def test_explicit_out_forms(self):
        self.assertEqual(explicit_out(["--out", str(self.ABSOLUTE / "one")]), self.ABSOLUTE / "one")
        self.assertEqual(explicit_out([f"--out={self.ABSOLUTE / 'two'}"]), self.ABSOLUTE / "two")
        self.assertEqual(explicit_out(["--out", "relative-out"]), ROOT / "relative-out")
        self.assertIsNone(explicit_out(["--only", "sign-up"]))

    def test_command_adds_out_only_when_absent(self):
        apple = self.ABSOLUTE / "apple"
        command = e2e_command("ios", ["--only", "sign-up"], apple)
        self.assertEqual(command[-2:], ["--out", str(apple)])
        supplied = e2e_command("ios", ["--out", str(self.ABSOLUTE / "yours")], apple)
        self.assertEqual(supplied.count("--out"), 1)
        self.assertNotIn(str(apple), supplied)


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "test":
        sys.argv = [sys.argv[0]] + sys.argv[2:]
        unittest.main()
    raise SystemExit(main())
