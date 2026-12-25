"""Evidence checks for e2e proof captures.

The checks are deliberately PNG-header-based: evidence validation must not need Pillow. Capture sizes are
logical sizes scaled by the host's pixel density, never OS window chrome. Android size checks are skipped:
the device pipeline's pixels include device chrome/scale outside the logical window contract, but presence and
readability are still checked.
"""
import json
import math
import shlex
import struct
from pathlib import Path

PRINT_PREVIEW_SIZE_ENV = "BIR_PRINT_PREVIEW_SIZE"
SCALE_CANDIDATES = (1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 3.0)
# Hosts rasterize a fractional logical-pixel product to the nearest whole pixel. Half a pixel still rejects a
# one-point logical error because the smallest supported scale is 1x.
PIXEL_ROUNDING_TOLERANCE = 0.5 + 1e-9
VIEWPORT_PRESETS = {"phone": (390.0, 844.0), "tablet": (820.0, 1180.0),
                    "laptop": (1280.0, 800.0), "desktop": (1440.0, 900.0)}


def png_size(path):
    """The pixel size of a PNG, from its IHDR."""
    data = Path(path).read_bytes()[:24]
    if len(data) < 24 or data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path}: not a PNG")
    width, height = struct.unpack(">II", data[16:24])
    if width <= 0 or height <= 0:
        raise ValueError(f"{path}: empty PNG dimensions")
    return width, height


def parse_size(text):
    """Parse WIDTHxHEIGHT, or None."""
    try:
        width, height = str(text).lower().split("x", 1)
        size = (float(width), float(height))
    except (TypeError, ValueError):
        return None
    return size if all(math.isfinite(part) and part > 0 for part in size) else None


def capture_size_matches(actual_size, expected_size, target=None, form_factor=None, scale=None):
    """Whether pixel dimensions can be the logical window size at a normal host scale.

    A supplied/measured scale is matched exactly except for whole-pixel rounding of fractional products. Without one,
    macOS Retina captures commonly double logical points and Windows DPI captures commonly use fractional scales, so
    accept rounded products at the supported scales; never use OS chrome as an excuse for extra pixels. `target` and
    `form_factor` do not alter scale.
    """
    try:
        width, height = actual_size
        expected_width, expected_height = expected_size
    except (TypeError, ValueError):
        return False
    if not all(math.isfinite(value) and value > 0 for value in (expected_width, expected_height)):
        return False
    scales = [scale] if isinstance(scale, (int, float)) and not isinstance(scale, bool) and math.isfinite(scale) \
        and scale > 0 else SCALE_CANDIDATES
    for candidate in scales:
        if (abs(width - expected_width * candidate) <= PIXEL_ROUNDING_TOLERANCE
                and abs(height - expected_height * candidate) <= PIXEL_ROUNDING_TOLERANCE):
            return True
    return False


def measured_capture_scale(pixel_size, logical_size):
    """The supported host scale whose logical-size products round to these pixel dimensions, when one matches."""
    try:
        width, height = pixel_size
        logical_width, logical_height = logical_size
    except (TypeError, ValueError):
        return None
    if not all(math.isfinite(value) and value > 0 for value in (logical_width, logical_height)):
        return None
    for scale in SCALE_CANDIDATES:
        if (abs(width - logical_width * scale) <= PIXEL_ROUNDING_TOLERANCE
                and abs(height - logical_height * scale) <= PIXEL_ROUNDING_TOLERANCE):
            return scale
    return None


def capture_size_problem(path, expected_size, target=None, form_factor=None, scale=None):
    """The failure sentence when a capture is not its window's expected logical size, else None."""
    if not path:
        return "capture is missing"
    try:
        width, height = png_size(path)
    except (OSError, ValueError, TypeError):
        return f"{path}: capture is missing, unreadable, or not a PNG"
    expected_width, expected_height = expected_size
    if capture_size_matches((width, height), expected_size, target, form_factor, scale=scale):
        return None
    return (f"{path}: capture is {width}x{height} px, not its window's logical "
            f"{expected_width:g}x{expected_height:g} at a supported scale")


def param_value(value, params=None):
    """Resolve one whole `$param` / `${param}` spelling, leaving every other value unchanged."""
    if isinstance(value, str) and value.startswith("$") and params:
        key = value[2:-1] if value.startswith("${") and value.endswith("}") else value[1:]
        return params.get(key)
    return value


def number_value(value, params=None):
    """A positive finite point value, resolving one whole `$param` string when params are supplied."""
    value = param_value(value, params)
    if isinstance(value, str):
        try:
            value = float(value)
        except ValueError:
            return None
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return None
    return float(value) if math.isfinite(value) and value > 0 else None


def json_step_info(data, params=None):
    """Capture and viewport facts by id for a JSON recipe."""
    info = {}
    viewport = None
    for index, step in enumerate(data.get("steps") or [], 1):
        if not isinstance(step, dict):
            continue
        step_id = str(step.get("id") or f"s{index}")
        op = step.get("op")
        capture = op == "screenshot" or step.get("screenshot") is True
        item = {"op": op, "capture": capture, "flagged": step.get("screenshot") is True,
                "explicit_print": capture and step.get("target") == "print-window",
                "viewport": None}
        if op == "viewport":
            preset = VIEWPORT_PRESETS.get(str(param_value(step.get("preset"), params) or ""))
            width = number_value(step.get("width"), params)
            height = number_value(step.get("height"), params)
            if preset:
                viewport = preset
                item["viewport"] = viewport
            elif width is not None and height is not None:
                viewport = (width, height)
                item["viewport"] = viewport
        item["declared_viewport"] = viewport
        info[step_id] = item
    return info


def wants_step_info(text, params=None):
    """Capture and viewport facts by generated sN id for a `.wants` recipe."""
    info = {}
    viewport = None
    step_number = 0
    for line in text.split("\n"):
        if line.endswith("\r"):
            line = line[:-1]
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        try:
            tokens = shlex.split(line, comments=False, posix=True)
        except ValueError:
            continue
        if not tokens:
            continue
        step_number += 1
        step_id = f"s{step_number}"
        op = tokens[0].replace("-", "_")
        rest = tokens[1:]
        item = {"op": op, "capture": op == "screenshot" or "--screenshot" in rest,
                "flagged": "--screenshot" in rest, "explicit_print": False, "viewport": None}
        if op == "screenshot":
            for index, token in enumerate(rest):
                if token == "--target" and index + 1 < len(rest) and rest[index + 1] == "print-window":
                    item["explicit_print"] = True
                elif token.startswith("target=") and token.split("=", 1)[1] == "print-window":
                    item["explicit_print"] = True
        elif item["capture"] and rest and rest[0] == "print-window":
            item["explicit_print"] = True
        if op == "viewport":
            positional = [token for token in rest if not token.startswith("--")]
            width = height = None
            if len(positional) >= 2:
                width, height = number_value(positional[0], params), number_value(positional[1], params)
            for token in rest:
                if token.startswith("width="):
                    width = number_value(token.split("=", 1)[1], params)
                elif token.startswith("height="):
                    height = number_value(token.split("=", 1)[1], params)
            if width is not None and height is not None:
                viewport = (width, height)
                item["viewport"] = viewport
        item["declared_viewport"] = viewport
        info[step_id] = item
    return info


def recipe_step_info(recipe_path, params=None):
    """Capture/viewport facts of one recipe, JSON or `.wants`; unreadable input contributes no checks."""
    try:
        text = Path(recipe_path).read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError):
        return {}
    if str(recipe_path).endswith(".json") or text.lstrip().startswith("{"):
        try:
            return json_step_info(json.loads(text), params)
        except json.JSONDecodeError:
            return {}
    return wants_step_info(text, params)


def receipt_size(value):
    if not isinstance(value, dict):
        return None
    width, height = number_value(value.get("width")), number_value(value.get("height"))
    return (width, height) if width is not None and height is not None else None


def capture_path(step):
    """The proof capture path of one receipt step, guarding non-object result/screenshot values.

    A step that is both an explicit screenshot op and a flagged capture has two paths: the explicit op's
    scratch result and the flagged copy written inside the evidence folder. Proof owns the in-folder copy.
    """
    screenshot = step.get("screenshot")
    if isinstance(screenshot, dict):
        return screenshot.get("path")
    result = step.get("result")
    if isinstance(result, dict) and result.get("path"):
        return result.get("path")
    return None


def capture_problems(recipe_path, receipt, env, target=None, form_factor=None, params=None, use_launch_env=True):
    """Capture-size problems as structured dicts: step, path and problem.

    The receipt viewport result measures the capture scale while the recipe declaration remains the intended logical
    size, so a wrongly sized viewport cannot impersonate the declaration at another scale. `.wants` has no viewport
    spelling in pinned gpui-agent, so only its print-window captures can be sized. Android captures still must exist
    and decode as PNGs, but their device pixels are outside this logical-window contract so their size is unchecked.
    """
    if not isinstance(receipt, dict):
        return []
    info = recipe_step_info(recipe_path, params)
    print_size = parse_size((env or {}).get(PRINT_PREVIEW_SIZE_ENV, "")) if use_launch_env else None
    declared_viewport = None
    actual_viewport = None
    problems = []
    for step in receipt.get("steps") or []:
        if not isinstance(step, dict):
            continue
        step_id = str(step.get("id") or "")
        step_info = info.get(step_id, {})
        if step_info.get("op") == "viewport":
            result_size = receipt_size(step.get("result"))
            if step_info.get("viewport"):
                declared_viewport = step_info["viewport"]
            elif result_size:
                declared_viewport = None
            actual_viewport = result_size or step_info.get("viewport") or actual_viewport
            continue
        path = capture_path(step)
        capture = bool(step_info.get("capture"))
        if not capture:
            continue
        if step_info.get("explicit_print"):
            size = print_size
        else:
            size = declared_viewport or actual_viewport or step_info.get("declared_viewport")
        if not path:
            problems.append({"step": step_id, "path": path, "problem": "capture is missing"})
            continue
        try:
            pixel_size = png_size(path)
        except (OSError, ValueError, TypeError):
            problems.append({"step": step_id, "path": path,
                             "problem": f"{path}: capture is missing, unreadable, or not a PNG"})
            continue
        if target == "android" or not size:
            continue
        logical_size = actual_viewport or step_info.get("declared_viewport")
        if step_info.get("explicit_print") and logical_size and size and logical_size != size:
            logical_size = None
        capture_scale = measured_capture_scale(pixel_size, logical_size)
        if capture_scale is None and logical_size:
            width, height = pixel_size
            expected_width, expected_height = size
            problem = (f"{path}: capture is {width}x{height} px, not its window's logical "
                       f"{expected_width:g}x{expected_height:g} at the measured viewport scale")
        else:
            problem = capture_size_problem(path, size, target, form_factor, scale=capture_scale)
        if problem:
            problems.append({"step": step_id, "path": path, "problem": problem})
    return problems
