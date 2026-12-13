"""Evidence checks for e2e proof captures.

The checks are deliberately byte- and PNG-header-based: evidence validation must not need Pillow.
"""
import hashlib
import json
import struct
from pathlib import Path

PRINT_PREVIEW_SIZE_ENV = "BIR_PRINT_PREVIEW_SIZE"


def png_size(path):
    """The pixel size of a PNG, from its IHDR."""
    data = Path(path).read_bytes()[:24]
    if len(data) < 24 or data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path}: not a PNG")
    return struct.unpack(">II", data[16:24])


def md5(path):
    return hashlib.md5(Path(path).read_bytes()).hexdigest()


def parse_size(text):
    """Parse WIDTHxHEIGHT, or None."""
    try:
        width, height = str(text).lower().split("x", 1)
        size = (int(width), int(height))
    except (TypeError, ValueError):
        return None
    return size if all(part > 0 for part in size) else None


CHROME_HEIGHT_ALLOWANCE = {"macos": 0, "windows": 80, "linux": 80}


def capture_size_matches(actual_size, expected_size, target=None, form_factor=None):
    """Whether a capture size can be its window's declared content size on this target.

    Receipts do not carry the tree's bounds at the instant of capture. Desktop window captures may include
    non-client chrome, so the width must match exactly while the height may be taller by that target's chrome
    allowance. Phone captures stay exact; callers invoke this only when a size is declared.
    """
    if actual_size == expected_size:
        return True
    width, height = actual_size
    expected_width, expected_height = expected_size
    allowance = 0 if form_factor == "phone" else CHROME_HEIGHT_ALLOWANCE.get(target or "", 0)
    return width == expected_width and expected_height < height <= expected_height + allowance


def capture_size_problem(path, expected_size, target=None, form_factor=None):
    """The failure sentence when a capture is not its window's expected pixel size, else None."""
    try:
        width, height = png_size(path)
    except (OSError, ValueError):
        return None
    expected_width, expected_height = expected_size
    if capture_size_matches((width, height), expected_size, target, form_factor):
        return None
    return f"{path}: capture is {width}x{height}, not its window's expected {expected_width}x{expected_height}"


def byte_identical_problem(before_path, after_path):
    """The failure sentence when a before/after pair is the same bytes, naming both files."""
    try:
        before_md5, after_md5 = md5(before_path), md5(after_path)
    except OSError:
        return None
    if before_md5 != after_md5:
        return None
    return f"{before_path}: byte-identical to {after_path} (md5 {before_md5})"


def screenshot_expectations(recipe_path, env):
    """The expected capture size by step id in a JSON recipe whose window size is declared.

    A viewport step declares the app window's capture size from that point on. An explicit print-window
    capture instead uses the test print preview size, because that capture must not silently be the main
    window behind the preview.
    """
    try:
        data = json.loads(Path(recipe_path).read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, json.JSONDecodeError):
        return {}
    print_size = parse_size((env or {}).get(PRINT_PREVIEW_SIZE_ENV, ""))
    viewport = None
    expected = {}
    for step in data.get("steps", []):
        if not isinstance(step, dict):
            continue
        if step.get("op") == "viewport":
            width, height = step.get("width"), step.get("height")
            if isinstance(width, int) and isinstance(height, int) and width > 0 and height > 0:
                viewport = (width, height)
            continue
        captures = step.get("op") == "screenshot" or step.get("screenshot") is True
        if not captures or not step.get("id"):
            continue
        size = print_size if step.get("target") == "print-window" else viewport
        if size:
            expected[step["id"]] = size
    return expected


def capture_problems(recipe_path, receipt, env, target=None, form_factor=None):
    """Failures for captures whose PNG is not the expected size of the window they claim to show."""
    if not isinstance(receipt, dict):
        return []
    expected = screenshot_expectations(recipe_path, env)
    problems = []
    for step in receipt.get("steps") or []:
        size = expected.get(step.get("id"))
        if size is None:
            continue
        result = step.get("result") or {}
        path = result.get("path") or (step.get("screenshot") or {}).get("path")
        if not path:
            continue
        problem = capture_size_problem(path, size, target, form_factor)
        if problem:
            problems.append((step.get("id"), problem))
    return problems
