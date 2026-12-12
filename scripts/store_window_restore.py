"""The window size a store-shots run leaves behind, put back.

The e2e store-shots suites resize the app's window for their shots. The app keeps
the last size in `nsh.window:main` of its machine-wide storage.json (one per
platform, where the platform hosts keep it: `%APPDATA%\\dev.goldcoders.bir` on
Windows, `~/Library/Application Support/dev.goldcoders.bir` on macOS,
`$XDG_DATA_HOME/dev.goldcoders.bir` or `~/.local/share` on Linux), so without this
script the next launch of the real app opens at the suite's size instead of the
one its user left. A recipe cannot fix it: the kit settles a resize before
reporting it and the runner ends the app first. This wraps the runner instead:
it remembers the entry before the run and writes it back after, whatever the
exit code, touching nothing else in the file.

Usage: store_window_restore.py wrap <target> -- <command...>
"""

import importlib.util
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

KEY = "nsh.window:main"
ROOT = Path(__file__).resolve().parent.parent
SPEC = importlib.util.spec_from_file_location("e2e_runner", ROOT / "scripts" / "e2e" / "runner.py")
RUNNER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(RUNNER)


def roaming_window_storage_path(env):
    """The Windows window-state file: the app keeps it under %APPDATA% (Roaming), not %LOCALAPPDATA% — the
    runner's platform_default_data_dir answers the install data dir, which is a different folder on Windows."""
    base = env.get("APPDATA")
    return Path(base) / "dev.goldcoders.bir" / "storage.json" if base else None


def storage_path(target):
    """The machine-wide storage.json of dev.goldcoders.bir on `target`, as the app computes it."""
    if target == "windows":
        return roaming_window_storage_path(os.environ)
    folder = RUNNER.platform_default_data_dir(target)
    return Path(folder) / "storage.json" if folder else None


def read_entries(path):
    try:
        data = json.loads(Path(path).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    return data if isinstance(data, dict) else None


def save(path):
    """The state before the run: whether the file was there and the entry it held."""
    entries = read_entries(path)
    if entries is None:
        return {"file": False, "had_key": False, "value": None}
    return {"file": True, "had_key": KEY in entries, "value": entries.get(KEY)}


def put_back(path, state):
    """Write the remembered entry back into `path`, leaving every other key as the run left it."""
    entries = read_entries(path)
    if entries is None:
        return
    if state["had_key"]:
        entries[KEY] = state["value"]
    else:
        entries.pop(KEY, None)
    if not entries and not state["file"]:
        try:
            Path(path).unlink()
        except OSError:
            pass
        return
    fd, tmp = tempfile.mkstemp(dir=str(Path(path).parent), suffix=".tmp")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as out:
            json.dump(entries, out)
        os.replace(tmp, path)
    except OSError:
        try:
            os.unlink(tmp)
        except OSError:
            pass


def wrap(path, argv):
    """Run `argv` with the entry at `path` restored afterwards; the command's exit code."""
    state = save(path)
    try:
        return subprocess.run(argv).returncode
    finally:
        put_back(path, state)


def main(argv):
    if len(argv) >= 4 and argv[1] == "wrap":
        target = argv[2]
        if argv[3] != "--":
            print("usage: store_window_restore.py wrap <target> -- <command...>", file=sys.stderr)
            return 2
        path = storage_path(target)
        if path is None or target not in ("macos", "linux", "windows"):
            return subprocess.run(argv[4:]).returncode
        return wrap(path, argv[4:])
    print("usage: store_window_restore.py wrap <target> -- <command...>", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
