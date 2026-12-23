"""Every screen of another app that this app opens and waits for goes through nsh/shell/ownScreens.ts.

On Android the app stops under the camera, a picker, a folder dialog or the share sheet. Its lock takes that for the person leaving, unless the
request went through the one rule in nsh/lib/ownScreen.ts. nsh/shell/ownScreens.test.tsx walks through every entry of
ownScreens.ts; these checks keep every other file from opening such a screen by itself.
"""

import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OWNER = "nsh/shell/ownScreens.ts"
# The kit's modules whose calls show another app's screen and wait for its answer.
SYSTEM_IMPORT = re.compile(r'import\s+(?!type\b)\{([^}]*)\}\s*from\s*"nsh(?:-extra)?"')
SYSTEM_MODULES = {"Picker", "Camera", "Share"}
# The host functions that open the host's file or folder dialog, and why one may be called elsewhere.
HOST_DIALOGS = {"import_archive": OWNER, "legacy_scan_folder": OWNER, "export_profile": "Android writes straight to Downloads"}
# The wrappers of every host function; fixtures and tests replace the calls.
WRAPPERS = {"nsh/bir/functions.ts"}


def pages() -> dict[str, str]:
    """The app's own sources by path: no tests, no fixtures, no type files."""
    found = {}
    for path in sorted((ROOT / "nsh").rglob("*.ts*")):
        name = path.relative_to(ROOT).as_posix()
        parts = set(path.relative_to(ROOT).parts)
        if path.suffix not in {".ts", ".tsx"} or parts & {".nsh", "node_modules", "target"}:
            continue
        if re.search(r"(\.test\.tsx?|\.d\.ts|Demo\.tsx|/testing\.ts)$", name) or name in WRAPPERS:
            continue
        found[name] = path.read_text(encoding="utf-8")
    return found


def system_modules(source: str) -> set[str]:
    names = {name.split(" as ")[0].strip() for group in SYSTEM_IMPORT.findall(source) for name in group.split(",")}
    return names & SYSTEM_MODULES


class OwnScreenTests(unittest.TestCase):
    def test_the_check_reads_an_import(self):
        self.assertEqual(system_modules('import { effect, Picker as P, View } from "nsh";'), {"Picker"})
        self.assertEqual(system_modules('import { Camera } from "nsh-extra";'), {"Camera"})
        self.assertEqual(system_modules('import type { PickedImage } from "nsh-extra";'), set())

    def test_the_camera_the_pickers_and_the_share_sheet_are_opened_in_one_place(self):
        openers = {name: system_modules(source) for name, source in pages().items() if system_modules(source)}
        self.assertEqual(openers, {OWNER: SYSTEM_MODULES}, "open it through ownScreens (nsh/shell/ownScreens.ts)")

    def test_the_host_dialogs_are_asked_for_in_one_place(self):
        for function, place in HOST_DIALOGS.items():
            if place != OWNER:
                continue
            callers = [name for name, source in pages().items() if re.search(rf"\b{function}\b", source)]
            self.assertEqual(callers, [OWNER], f"ask for {function} through ownScreens (nsh/shell/ownScreens.ts)")

    def test_every_host_function_with_a_dialog_is_known_here(self):
        found = set()
        for path in sorted((ROOT / "crates/bir-app-api/src").rglob("*.rs")):
            source = path.read_text(encoding="utf-8").split("\nmod tests {")[0]
            function = None
            for line in source.splitlines():
                if declared := re.match(r"(?:pub(?:\([a-z]+\))? )?fn (\w+)", line):
                    function = declared[1]
                elif re.match(r"\s+after_path_prompt\(", line):
                    found.add(function)
        self.assertEqual(found, set(HOST_DIALOGS), "a new host dialog needs its entry in nsh/shell/ownScreens.ts")


if __name__ == "__main__":
    unittest.main()
