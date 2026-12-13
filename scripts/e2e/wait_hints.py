"""Warnings for recipe `wait` steps used as settles.

`wait` is a readiness wait in gpui-agent (its hello handshake), not a pause. This module only judges
steps already parsed by the runner; it never makes a recipe invalid.
"""

WAIT_HINT_TEXT = "`wait` is a readiness wait (hello.ready); it does not pause. Settle on a state node with wait_until."
SETTLE_ID_WORDS = ("settle", "after", "pause", "fade")
# Recipes use both press and click for activation; shot/screenshot are the evidence operations.
FOLLOWING_STEP_OPS = {"press", "click", "shot", "screenshot", "type"}
DURATION_FIELDS = {"ms", "timeout_ms", "duration_ms", "seconds"}
DURATION_FLAGS = {"--ms", "--timeout-ms", "--timeout_ms", "--duration-ms", "--duration_ms", "--seconds"}
DURATION_ASSIGNMENTS = ("ms=", "timeout_ms=", "duration_ms=", "seconds=")


def wait_is_settle(step, following=None):
    """Whether one parsed step is a `wait` being used as a settle."""
    if step.get("op") != "wait":
        return False
    step_id = str(step.get("id") or "").lower()
    if any(word in step_id for word in SETTLE_ID_WORDS):
        return True
    if any(step.get(field) is not None for field in DURATION_FIELDS):
        return True
    tokens = step.get("tokens") or []
    if tokens and str(tokens[0]).replace(".", "", 1).isdigit():
        return True
    if any(token in DURATION_FLAGS or str(token).startswith(DURATION_ASSIGNMENTS) for token in tokens):
        return True
    return isinstance(following, dict) and following.get("op") in FOLLOWING_STEP_OPS


def settle_waits(steps):
    """The parsed `wait` steps of one recipe that look like settles."""
    return [step for index, step in enumerate(steps)
            if wait_is_settle(step, steps[index + 1] if index + 1 < len(steps) else None)]


def scan_recipes(recipes):
    """Map each recipe file to its settle-like waits. `recipes` is {file: parsed steps}."""
    found = {}
    for file, steps in recipes.items():
        waits = settle_waits(steps)
        if waits:
            found[file] = waits
    return found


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
            scan[path.relative_to(root).as_posix()] = recipe_steps(path)
        except Exception:
            scan[path.relative_to(root).as_posix()] = []
    return scan


def hint_lines(found, verbose=False):
    """The check command's warning lines: one summary, plus one line per file in verbose mode."""
    total = sum(len(steps) for steps in found.values())
    if not total:
        return []
    files = len(found)
    lines = [f"WARN  {total} settle-like `wait` step(s) in {files} recipe file(s): {WAIT_HINT_TEXT}"]
    if verbose:
        for file in sorted(found):
            ids = ", ".join(str(step.get("id") or "unnumbered") for step in found[file])
            lines.append(f"WARN  {file}: {len(found[file])} settle-like `wait` step(s) ({ids})")
    return lines
