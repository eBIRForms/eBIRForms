#!/usr/bin/env python3
"""What `just play-sign` may sign: only a bundle whose check passes.

    play_sign_guard.py BUNDLE

Refuses before any signing when:
- the name is not the unsigned final form (`<app>-Android-<version>-<build>.aab` — a `-refused.aab` one failed its
  check and was moved aside, a `-signed.aab` one is signed already), or the build number cannot be read from it;
- `scripts/android_bundle.py check` fails for the bundle with the package, the build number from its name, the
  target SDK of nsh/nsh.json and the Gmail rule of STORE_GMAIL — the same check `just play-bundle` ran. Never
  weakens android_bundle.py: this only calls it.

Standard library only.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import android_bundle  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
PACKAGE = "com.buwiz.ebirforms"
NAME = re.compile(r"^[^\W-][^/]*-Android-[0-9][^/]*-([1-9][0-9]*)\.aab$")


class Refusal(Exception):
    pass


def build_number(path: Path) -> int:
    """The version code from the bundle's final name; anything else is not signable."""
    if path.name.endswith("-refused.aab"):
        raise Refusal(f"{path.name} failed its check and was moved aside: it is never signed; build again with just play-bundle")
    if path.name.endswith("-signed.aab"):
        raise Refusal(f"{path.name} is signed already: sign the unsigned bundle play-bundle wrote")
    match = NAME.match(path.name)
    if not match:
        raise Refusal(f"{path.name} is not a bundle name play-bundle writes (<app>-Android-<version>-<build>.aab)")
    return int(match.group(1))


def target_sdk() -> int:
    """nsh/nsh.json's android.targetSdk, the same number the bundle check compares."""
    try:
        data = json.loads((ROOT / "nsh" / "nsh.json").read_text(encoding="utf-8"))
        return int(data["android"]["targetSdk"])
    except (OSError, ValueError, KeyError, TypeError) as error:
        raise Refusal(f"cannot read android.targetSdk from nsh/nsh.json ({error})")


def guard(bundle: Path, env: dict[str, str] | None = None) -> list[str]:
    """The problems that refuse BUNDLE for signing; empty when it may be signed."""
    env = os.environ if env is None else env
    try:
        version_code = build_number(bundle)
        sdk = target_sdk()
    except Refusal as refusal:
        return [str(refusal)]
    try:
        return android_bundle.check(bundle, PACKAGE, version_code, sdk, gmail=env.get("STORE_GMAIL") == "1")
    except android_bundle.BundleError as error:
        return [str(error)]
    except OSError as error:
        return [f"cannot read {bundle}: {error}"]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("bundle", type=Path)
    args = parser.parse_args(argv)
    problems = guard(args.bundle)
    for problem in problems:
        print(f"❌ play-sign: {problem}", file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
