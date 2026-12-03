"""No wide-desktop-only testID in a recipe a phone or narrow-Linux host can run.

Linux opens its desktop window narrow (420 px), so it shows `Narrow.tsx`, not the wide `Sidebar.tsx` account row.
The selector list is intentionally explicit and small; extend it with the wide/narrow source evidence when another
id proves to be layout-specific.
"""
import importlib.util
import json
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("e2e_runner", ROOT / "scripts" / "e2e" / "runner.py")
E2E = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(E2E)

# (selector, where the wide layout defines it, where the narrow layout's replacement is defined). The line check below
# keeps this evidence honest when the shell moves. Add rows here only with the same proof from the code.
DESKTOP_ONLY_SELECTORS = (
    ("account-row", ("nsh/shell/Sidebar.tsx", 81), ("nsh/shell/Narrow.tsx", 113, "nb-avatar")),
    ("menu-lock", ("nsh/shell/Sidebar.tsx", 95), ("nsh/shell/Narrow.tsx", 135, "nb-menu-lock")),
)
NARROW_TARGETS = {"ios": "phone", "android": "phone", "linux": "desktop"}


def line_of(root, file, number):
    try:
        return (root / file).read_text(encoding="utf-8").splitlines()[number - 1]
    except (OSError, IndexError):
        return ""


def candidate_files(entry, target, form_factor):
    """Every recipe file `entry` can select on this target, normal or after-send, primary or fallback."""
    files = []
    for allow_send in (False, True):
        chosen = E2E.planned_variant(entry, form_factor, target, allow_send)
        if chosen:
            files.append(chosen)
    fallback = E2E.fallback_variant(entry, form_factor)
    if fallback:
        files.append(fallback)
    return list(dict.fromkeys(files))


def selector_mentions(text, selector):
    """Whether one driver selector string names exactly this testID, including an explicit id: or a >> descendant."""
    parts = [part.strip() for part in str(text or "").split(">>")]
    return any(part in (selector, f"id:{selector}") for part in parts)


def recipe_selector_hits(path, selectors=DESKTOP_ONLY_SELECTORS):
    """The desktop-only selector hits of one recipe file: `(selector, op, where)`."""
    hits = []
    try:
        steps = E2E.recipe_steps(path)
    except Exception:
        return hits
    for index, step in enumerate(steps, 1):
        found = E2E.selectors(step)
        where = f"line {step.get('line')}" if step.get("line") else f"step {step.get('id') or index}"
        for selector, *_ in selectors:
            if any(selector_mentions(item, selector) for item in found):
                hits.append((selector, str(step.get("op") or "?"), where))
    return hits


def suite_files(root):
    """The suite JSON files under a tree (not recipe JSON files, which have steps rather than recipes)."""
    base = root / "agent-recipes" / "e2e"
    for path in sorted(base.glob("*.json")):
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            continue
        if data.get("v") == 1 and isinstance(data.get("recipes"), list):
            yield path, data


def desktop_only_recipe_tuples(root):
    """Every hit as `(suite, entry, target, recipe, selector)`, scanning what ios, android and narrow Linux can select."""
    root = Path(root)
    hits = []
    for suite_path, suite in suite_files(root):
        base = suite_path.parent
        for index, entry in enumerate(suite["recipes"], 1):
            name = entry.get("name") or f"recipe {index}"
            for target, form_factor in NARROW_TARGETS.items():
                for recipe in candidate_files(entry, target, form_factor):
                    path = (base / recipe).resolve()
                    if not path.is_file():
                        continue
                    for selector, _op, _where in recipe_selector_hits(path):
                        hits.append((suite_path.relative_to(root).as_posix(), name, target, recipe, selector))
    return hits


def desktop_only_recipe_hits(root):
    """Every hit as one sentence."""
    return [f"{suite}:{name}: {target} can run {recipe}, which uses desktop-only `{selector}`"
            for suite, name, target, recipe, selector in desktop_only_recipe_tuples(root)]


# Main's already-present hits when this ratchet was added. They are listed here once so this check stops NEW cases
# without pretending to repair unrelated suites in the same pull request; remove a row when its recipe is fixed.
# A hit is (suite, entry, target, recipe, selector). Any new target/recipe/selector combination fails below.
LEGACY_MAIN_HITS = {
    ('agent-recipes/e2e/lock-no-biometric.json', 'lock-no-biometric', 'android', 'lock-no-biometric.wants', 'account-row'),
    ('agent-recipes/e2e/lock-no-biometric.json', 'lock-no-biometric', 'android', 'lock-no-biometric.wants', 'menu-lock'),
    ('agent-recipes/e2e/lock-no-biometric.json', 'lock-no-biometric', 'ios', 'lock-no-biometric.wants', 'account-row'),
    ('agent-recipes/e2e/lock-no-biometric.json', 'lock-no-biometric', 'ios', 'lock-no-biometric.wants', 'menu-lock'),
    ('agent-recipes/e2e/lock-no-biometric.json', 'lock-no-biometric', 'linux', 'lock-no-biometric.wants', 'account-row'),
    ('agent-recipes/e2e/lock-no-biometric.json', 'lock-no-biometric', 'linux', 'lock-no-biometric.wants', 'menu-lock'),
    ('agent-recipes/e2e/profile-export-mock.json', 'export-profile-seam', 'android', 'export-profile-seam.wants', 'account-row'),
    ('agent-recipes/e2e/profile-export-mock.json', 'export-profile-seam', 'ios', 'export-profile-seam.wants', 'account-row'),
    ('agent-recipes/e2e/profile-export-mock.json', 'export-profile-seam', 'linux', 'export-profile-seam.wants', 'account-row'),
    ('agent-recipes/e2e/profile-import-undo-mock.json', 'import-profile-seam', 'android', 'import-profile-seam.wants', 'account-row'),
    ('agent-recipes/e2e/profile-import-undo-mock.json', 'import-profile-seam', 'ios', 'import-profile-seam.wants', 'account-row'),
    ('agent-recipes/e2e/profile-import-undo-mock.json', 'import-profile-seam', 'linux', 'import-profile-seam.wants', 'account-row'),
    ('agent-recipes/e2e/profile-import-undo-mock.json', 'undo-import-seam', 'android', 'undo-import-seam.wants', 'account-row'),
    ('agent-recipes/e2e/profile-import-undo-mock.json', 'undo-import-seam', 'ios', 'undo-import-seam.wants', 'account-row'),
    ('agent-recipes/e2e/profile-import-undo-mock.json', 'undo-import-seam', 'linux', 'undo-import-seam.wants', 'account-row'),
    ('agent-recipes/e2e/second-account.json', 'sign-out-a', 'linux', 'sign-out-mock-desktop.wants', 'account-row'),
    ('agent-recipes/e2e/second-account.json', 'sign-out-b', 'linux', 'sign-out-mock-desktop.wants', 'account-row'),
    ('agent-recipes/e2e/sign-out-mock.json', 'sign-out-mock', 'linux', 'sign-out-mock-desktop.wants', 'account-row'),
    ('agent-recipes/e2e/store-shots-apple.json', 'store-capture', 'linux', 'store-capture-desktop.json', 'account-row'),
    ('agent-recipes/e2e/store-shots.json', 'store-10-main-dark', 'linux', 'store-10-main-dark.json', 'account-row'),
    ('agent-recipes/e2e/windows-hello-no-hardware.json', 'windows-hello-no-hardware', 'android', 'windows-hello-no-hardware.wants', 'account-row'),
    ('agent-recipes/e2e/windows-hello-no-hardware.json', 'windows-hello-no-hardware', 'android', 'windows-hello-no-hardware.wants', 'menu-lock'),
    ('agent-recipes/e2e/windows-hello-no-hardware.json', 'windows-hello-no-hardware', 'ios', 'windows-hello-no-hardware.wants', 'account-row'),
    ('agent-recipes/e2e/windows-hello-no-hardware.json', 'windows-hello-no-hardware', 'ios', 'windows-hello-no-hardware.wants', 'menu-lock'),
    ('agent-recipes/e2e/windows-hello-no-hardware.json', 'windows-hello-no-hardware', 'linux', 'windows-hello-no-hardware.wants', 'account-row'),
    ('agent-recipes/e2e/windows-hello-no-hardware.json', 'windows-hello-no-hardware', 'linux', 'windows-hello-no-hardware.wants', 'menu-lock'),
}


class DesktopOnlySelectorTests(unittest.TestCase):
    def test_selector_evidence_lines_are_current(self):
        for selector, (file, line), (narrow_file, narrow_line, narrow_selector) in DESKTOP_ONLY_SELECTORS:
            with self.subTest(selector=selector):
                self.assertIn(f'testID="{selector}"', line_of(ROOT, file, line), f"{file}:{line}")
                self.assertIn(f'testID="{narrow_selector}"', line_of(ROOT, narrow_file, narrow_line),
                              f"{narrow_file}:{narrow_line}")

    def test_no_desktop_only_selector_in_a_phone_or_narrow_linux_recipe(self):
        hits = desktop_only_recipe_tuples(ROOT)
        new = sorted(set(hits) - LEGACY_MAIN_HITS)
        problems = [f"{suite}:{name}: {target} can run {recipe}, which uses desktop-only `{selector}`"
                    for suite, name, target, recipe, selector in new]
        self.assertEqual([], problems, "\n" + "\n".join(problems))

    def test_the_legacy_main_hit_list_is_exact(self):
        # The ratchet names every hit on main today; a fixed recipe must have its row removed rather than leaving a stale allowance.
        self.assertEqual(sorted(LEGACY_MAIN_HITS), sorted(set(desktop_only_recipe_tuples(ROOT))))

    def test_the_scanner_names_the_lock_forgot_shape(self):
        # The shape #1061 introduced: iOS selects owner-proof, while narrow Linux falls through to the generic mock file.
        entry = {"name": "lock-forgot-mock", "file": "lock-forgot-mock.wants", "ios": "lock-forgot-owner-proof.wants"}
        self.assertEqual(candidate_files(entry, "ios", "phone"), ["lock-forgot-owner-proof.wants"])
        self.assertEqual(candidate_files(entry, "linux", "desktop"), ["lock-forgot-mock.wants"])


if __name__ == "__main__":
    unittest.main()
