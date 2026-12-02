#!/usr/bin/env python3
"""Compare one rehearsed undo pair table by table."""
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def digest(database):
    out = subprocess.run(
        [sys.executable, os.path.join(ROOT, "scripts", "a2_table_digests.py"), database],
        capture_output=True,
        text=True,
    )
    if out.returncode != 0:
        raise RuntimeError(out.stderr.strip())
    return json.loads(out.stdout)["tables"]


def compare_pair(pair):
    original = digest(f"{pair}/original.db")
    restored = digest(f"{pair}/restored.db")
    if original == restored:
        print(f"{pair}: every table equal ({len(original)} tables)")
        return True
    missing = sorted(set(original) ^ set(restored))
    different = sorted(
        table for table in original
        if table in restored and original[table] != restored[table]
    )
    print(
        f"{pair}: tables differ — only on one side: {missing}; different content: {different}",
        file=sys.stderr,
    )
    return False


if __name__ == "__main__":
    sys.exit(0 if compare_pair(sys.argv[1]) else 1)
