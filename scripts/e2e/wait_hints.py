"""Warnings for recipe `wait` steps used as settles.

`wait` is a readiness wait in gpui-agent (its hello handshake), not a pause. This module only judges
steps already parsed by the runner; it never makes a recipe invalid.
"""
import os
from pathlib import Path

WAIT_HINT_TEXT = "`wait` is a readiness wait (hello.ready); it does not pause. Settle on a state node with wait_until."
SETTLE_ID_WORDS = ("settle", "pause", "fade")
# Actions and assertions after a wait imply the author expected time to pass. `wait_until` alone is the correct
# readiness form; a screenshot flag on it is still evidence that the wait was being used as the settle before it.
FOLLOWING_STEP_OPS = {"press", "click", "shot", "screenshot", "type", "key", "set_value", "assert", "keybinding"}
VARIANT_KEYS = ("phone", "desktop", "macos", "linux", "windows", "ios", "android", "file")
TARGETS = ("macos", "linux", "windows", "ios", "android")
SCAN_HOSTS = (("macos", "desktop"), ("linux", "desktop"), ("windows", "desktop"), ("ios", "phone"), ("android", "phone"))


class RecipeScan(dict):
    """Parsed recipe steps plus the suite entries' variant maps, so cross-entry order never chains sibling variants."""

    def __init__(self, *args, entries=None, **kwargs):
        super().__init__(*args, **kwargs)
        self.entries = entries or []


def numbered_steps(file, steps):
    """`steps` with the ids gpui-agent reports: JSON keeps its own and `.wants` is s1, s2, ... in file order."""
    json_recipe = str(file).endswith(".json")
    return [dict(step, id=str(step.get("id") or f"s{index}")) if json_recipe or not step.get("id") else dict(step)
            for index, step in enumerate(steps, 1)]


def needs_list(step):
    needs = step.get("needs")
    if isinstance(needs, str):
        return [needs]
    return list(needs) if isinstance(needs, list) else []


def ordering_uses_wait(step, steps):
    """Whether the recipe graph uses a readiness wait as an ordering barrier."""
    if needs_list(step):
        return True
    step_id = step.get("id")
    return bool(step_id) and any(step_id in needs_list(other) for other in steps if other is not step)


def wait_is_settle(step, following=None, steps=None):
    """Whether one parsed step is a `wait` being used as a settle."""
    if step.get("op") != "wait":
        return False
    step_id = str(step.get("id") or "").lower()
    if any(word in step_id for word in SETTLE_ID_WORDS):
        return True
    if step.get("screenshot") is True:
        return True
    tokens = step.get("tokens") or []
    if tokens and str(tokens[0]).replace(".", "", 1).isdigit():
        return True
    if steps is not None and ordering_uses_wait(step, steps):
        return True
    if not isinstance(following, dict):
        return False
    return following.get("op") in FOLLOWING_STEP_OPS or following.get("screenshot") is True


def settle_waits(steps, following_steps=None):
    """The parsed `wait` steps of one recipe that look like settles.

    `following_steps` is the next recipe in suite order: a terminal wait whose next visible or asserting step lives
    in the next entry is the same settle pattern across an entry boundary.
    """
    found = []
    for index, step in enumerate(steps):
        following = steps[index + 1] if index + 1 < len(steps) else None
        if following is None and following_steps:
            following = following_steps[0]
        if wait_is_settle(step, following, steps):
            found.append(step)
    return found


def add_wait(found, file, step):
    waits = found.setdefault(file, [])
    step_id = step.get("id")
    if not any(existing is step or existing.get("id") == step_id for existing in waits):
        waits.append(step)


def scan_variant(variants, form_factor, target):
    """The scan key one host runs, following the runner's target/form-factor/file precedence."""
    if target in TARGETS and variants.get(target):
        return variants[target]
    if variants.get(form_factor):
        return variants[form_factor]
    return variants.get("file")


def scan_recipes(recipes, chain_entries=False):
    """Map each recipe file to its settle-like waits.

    A suite scan chains one entry's terminal wait to the first step of the entry after it, using the variant a
    real host would run. Sibling phone/desktop/target variants of the same entry are alternatives, never a chain.
    """
    found = {}
    items = list(recipes.items())
    entries = getattr(recipes, "entries", None) if chain_entries else None
    for index, (file, steps) in enumerate(items):
        following_steps = None
        if chain_entries and entries is None and index + 1 < len(items):
            following_steps = items[index + 1][1]
        for step in settle_waits(steps, following_steps):
            add_wait(found, file, step)
    if not entries:
        return found
    for index, variants in enumerate(entries[:-1]):
        following_variants = entries[index + 1]
        for target, form_factor in SCAN_HOSTS:
            file = scan_variant(variants, form_factor, target)
            following_file = scan_variant(following_variants, form_factor, target)
            steps = recipes.get(file) if file else None
            following_steps = recipes.get(following_file) if following_file else None
            if not steps or not following_steps:
                continue
            terminal = steps[-1]
            if wait_is_settle(terminal, following_steps[0], steps):
                add_wait(found, file, terminal)
    return {file: waits for file, waits in found.items() if waits}


def scan_tree(root, recipe_steps):
    """Parse every recipe file under `root` and map its root-relative name to its parsed steps.

    Unparseable files contribute no warnings: the recipe checker's own parse errors remain the hard failure.
    """
    scan = {}
    root = root.resolve()
    for path in sorted(root.rglob("*")):
        if path.suffix not in (".json", ".wants") or not path.is_file():
            continue
        try:
            scan[path.relative_to(root).as_posix()] = numbered_steps(path, recipe_steps(path))
        except Exception:
            scan[path.relative_to(root).as_posix()] = []
    return scan


def scan_suite(suite, recipe_steps):
    """Parse the recipe files `suite` names, once each, and remember each entry's variants in suite order."""
    scan = RecipeScan()
    base = Path(suite["_dir"])

    def add_file(name):
        path = (base / name).resolve()
        key = str(path)
        if key in scan or not path.is_file() or path.suffix not in (".json", ".wants"):
            return key if key in scan else None
        try:
            scan[key] = numbered_steps(path, recipe_steps(path))
        except Exception:
            scan[key] = []
        return key

    for entry in suite.get("recipes", []):
        variants = {}
        for key in VARIANT_KEYS:
            if entry.get(key):
                file_key = add_file(entry[key])
                if file_key:
                    variants[key] = file_key
        scan.entries.append(variants)
        send_variants = entry.get("send_variants")
        if isinstance(send_variants, dict):
            for key in VARIANT_KEYS:
                if send_variants.get(key):
                    add_file(send_variants[key])
        fallback = entry.get("fallback")
        if isinstance(fallback, dict):
            for name in fallback.values():
                add_file(name)
        elif fallback:
            add_file(fallback)
    return scan


def display_file(file, root=None):
    """A recipe file relative to the checked suite's folder when it lives there."""
    if root:
        try:
            return Path(os.path.relpath(Path(file).resolve(), Path(root).resolve())).as_posix()
        except (OSError, ValueError):
            pass
    return str(file)


def hint_lines(found, verbose=False, root=None):
    """The check command's warning lines: one summary, plus one line per file in verbose mode."""
    total = sum(len(steps) for steps in found.values())
    if not total:
        return []
    files = len(found)
    lines = [f"WARN  {total} settle-like `wait` step(s) in {files} recipe file(s): {WAIT_HINT_TEXT}"]
    if verbose:
        for file in sorted(found, key=lambda item: display_file(item, root)):
            ids = ", ".join(str(step.get("id") or "unnumbered") for step in found[file])
            lines.append(f"WARN  {display_file(file, root)}: {len(found[file])} settle-like `wait` step(s) ({ids})")
    return lines
