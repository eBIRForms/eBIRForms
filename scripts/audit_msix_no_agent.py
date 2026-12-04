"""Refuse a Microsoft Store MSIX payload built with the gpui agent.

The Windows packaging path cannot rely on how Cargo was invoked: a `CARGO` wrapper can add the `agent` feature even to
a release command. Like the macOS/iOS upload guard, this audit reads the artifact itself. Rust links gpui-agent into
the Windows executable, whose hello feature list contains `snapshot_compact`; that exact marker is shared with
scripts/agent_upload_guard.py so every platform rejects the same signal.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from agent_upload_guard import AGENT_MARKER

BINARY_SUFFIXES = {".exe", ".dll"}


def contains_agent_marker(path: Path) -> bool:
    tail = b""
    with path.open("rb") as stream:
        while chunk := stream.read(1024 * 1024):
            data = tail + chunk
            if AGENT_MARKER in data:
                return True
            tail = data[-(len(AGENT_MARKER) - 1):]
    return False


def audit_package_root(package_root: Path) -> list[Path]:
    if not package_root.is_dir():
        raise FileNotFoundError(f"MSIX payload directory not found: {package_root}")
    infected = []
    for path in sorted(p for p in package_root.rglob("*") if p.is_file() and p.suffix.lower() in BINARY_SUFFIXES):
        if contains_agent_marker(path):
            infected.append(path)
    return infected


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--package-root", type=Path, required=True, help="staged MSIX payload directory")
    args = parser.parse_args(argv)

    try:
        infected = audit_package_root(args.package_root)
    except OSError as error:
        print(f"FAIL no-agent audit could not read the MSIX payload: {error}", file=sys.stderr)
        return 1
    if infected:
        names = ", ".join(str(path.relative_to(args.package_root)) for path in infected)
        print(
            f"FAIL agent build marker {AGENT_MARKER.decode()} found in MSIX payload binary: {names}. "
            "An agent-enabled build must never enter a Microsoft Store package; rebuild without the agent feature.",
            file=sys.stderr,
        )
        return 1
    print(f"OK no-agent audit passed: no MSIX payload binary carries {AGENT_MARKER.decode()}.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
