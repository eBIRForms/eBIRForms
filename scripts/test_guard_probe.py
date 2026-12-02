"""Probe for the hidden `_test-guard-probe` recipes: exits 1 naming every guard-listed variable
visible in the process environment, 0 when none is. Run after a recipe's guard prologue (or
without it, as the control that proves just's dotenv-load really exports a planted .env)."""

import os
import sys
from pathlib import Path

NAMES_FILE = Path(__file__).resolve().parent / "test-guard-names.txt"


def guard_names():
    names = []
    for line in NAMES_FILE.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line and not line.startswith("#"):
            names.extend(line.split())
    return names


def main():
    names = guard_names()
    pins = {"EBIR_TEST_ENV", "BIR_AUTH_BYPASS", "BIR_SFTP_DRY_RUN", "BUWIZ_NO_KEYCHAIN"}
    leaked = [name for name in names if os.environ.get(name) and
              (name not in pins or os.environ.get(name) != "1")]
    bad = False
    for name in leaked:
        print(f"LEAKED {name}")
        bad = True
    skip = os.environ.get("BIR_DOTENV_SKIP", "")
    skip_names = [part for part in skip.replace(",", " ").split() if part]
    for name in names:
        if name not in skip_names:
            print(f"SKIP-MISSING {name}")
            bad = True
    for pin in ("EBIR_TEST_ENV", "BIR_AUTH_BYPASS", "BIR_SFTP_DRY_RUN", "BUWIZ_NO_KEYCHAIN"):
        if os.environ.get(pin) != "1":
            print(f"PIN-WRONG {pin}")
            bad = True
    if os.environ.get("GUARD_TEST_NEGATIVE"):
        print("NEGATIVE-SENTINEL-VISIBLE")
    print("clean" if not bad else "the guard is not tight")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
