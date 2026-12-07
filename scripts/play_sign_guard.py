#!/usr/bin/env python3
"""What `just play-sign` may sign: only a bundle whose check passes.

    play_sign_guard.py BUNDLE
        Check BUNDLE for signing (the play-bundle check, proved again).

    play_sign_guard.py stage BUNDLE
        Copy BUNDLE into a new private directory (mode 700), run the same check on the COPY and print
        `<copy> <sha256>`. What is signed is this copy: the original path is never read again, so a concurrent
        play-bundle recreating it cannot change what is signed.

    play_sign_guard.py verify COPY SHA256
        Refuse unless COPY still hashes to SHA256: run immediately before the signer reads COPY.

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
import hashlib
import json
import os
import re
import shutil
import sys
import tempfile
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


def carries_gmail(bundle: Path) -> bool:
    """Whether the bundle's libraries carry the Google client — read from the bundle itself, so signing does not
    depend on the caller's STORE_GMAIL: the same marker android_bundle.py's check looks for, in any phone ABI."""
    import zipfile
    try:
        with zipfile.ZipFile(bundle) as zf:
            for abi in sorted(android_bundle.PHONE_ABIS):
                name = f"base/lib/{abi}/{android_bundle.LIBRARY}"
                if name in zf.namelist():
                    return android_bundle.GOOGLE_CLIENT_MARKER in zf.read(name)
    except (OSError, zipfile.BadZipFile):
        pass
    return False


def guard(bundle: Path, env: dict[str, str] | None = None) -> list[str]:
    """The problems that refuse BUNDLE for signing; empty when it may be signed. The Gmail half of the check is
    the bundle's own truth: a bundle carrying the client is checked as a Gmail bundle, one without it is not —
    either way the check still proves the client is in every library or in none."""
    try:
        version_code = build_number(bundle)
        sdk = target_sdk()
    except Refusal as refusal:
        return [str(refusal)]
    try:
        return android_bundle.check(bundle, PACKAGE, version_code, sdk, gmail=carries_gmail(bundle))
    except android_bundle.BundleError as error:
        return [str(error)]
    except OSError as error:
        return [f"cannot read {bundle}: {error}"]


def stage(bundle: Path, env: dict[str, str] | None = None) -> tuple[Path, str]:
    """A private copy of BUNDLE whose check passes, and its sha256. Raises Refusal."""
    problems = guard(bundle, env)
    if problems:
        raise Refusal("; ".join(problems))
    folder = Path(tempfile.mkdtemp(prefix="play-sign-"))
    os.chmod(folder, 0o700)
    copy = folder / bundle.name
    shutil.copyfile(bundle, copy)
    # The copy, not the original, is what the check and the signature read: re-prove the copy itself.
    problems = guard(copy, env)
    if problems:
        raise Refusal("; ".join(problems))
    return copy, hashlib.sha256(copy.read_bytes()).hexdigest()


def verify(copy: Path, sha256: str) -> str | None:
    """None while COPY is the staged bytes; a refusal the moment anything altered them."""
    try:
        actual = hashlib.sha256(copy.read_bytes()).hexdigest()
    except OSError as error:
        return f"cannot read {copy}: {error}"
    if actual != sha256:
        return f"{copy} changed since its check (sha256 {actual}, was {sha256}): refuse to sign it"
    return None


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", nargs="?", default="check")
    parser.add_argument("bundle", type=Path)
    parser.add_argument("sha256", nargs="?")
    args = parser.parse_args(argv)
    problems: list[str] = []
    if args.command == "stage":
        try:
            copy, sha = stage(args.bundle)
        except Refusal as refusal:
            problems = [str(refusal)]
        else:
            print(f"{copy} {sha}")
    elif args.command == "verify":
        if not args.sha256:
            parser.error("verify needs the staged sha256")
        problems = [p for p in [verify(args.bundle, args.sha256)] if p]
    else:
        problems = guard(args.bundle)
    for problem in problems:
        print(f"❌ play-sign: {problem}", file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
