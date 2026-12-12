"""Read and check the one Native Shell kit pin file, nsh/kit-pins.toml."""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PIN_FILE = ROOT / "nsh" / "kit-pins.toml"
KEYS = (
    "kit_repository",
    "kit_branch",
    "kit_version",
    "kit_ref",
    "plug_repository",
    "plug_ref",
    "gpui_agent_version",
)
ENV_NAMES = {
    "kit_repository": "NSH_REPOSITORY",
    "kit_branch": "NSH_KIT_BRANCH",
    "kit_version": "NSH_KIT_VERSION",
    "kit_ref": "NSH_PINNED_REF",
    "plug_repository": "NSH_PLUG_REPOSITORY",
    "plug_ref": "NSH_PLUG_PINNED_REF",
    "gpui_agent_version": "GPUI_AGENT_VERSION",
}
LINE = re.compile(r'^([a-z_]+)\s*=\s*"([^"]*)"\s*$')
COMMIT = re.compile(r"^[0-9a-f]{40}$")
VERSION = re.compile(r"^[0-9]+\.[0-9]+\.[0-9]+$")


def read_pins(path: Path = PIN_FILE) -> dict[str, str]:
    pins: dict[str, str] = {}
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        match = LINE.match(line)
        if not match:
            raise ValueError(f"{path}:{number}: expected key = \"value\"")
        key, value = match.groups()
        if key not in KEYS:
            raise ValueError(f"{path}:{number}: unknown key {key}")
        if key in pins:
            raise ValueError(f"{path}:{number}: duplicate key {key}")
        pins[key] = value
    missing = [key for key in KEYS if key not in pins]
    if missing:
        raise ValueError(f"{path}: missing {', '.join(missing)}")
    for key in ("kit_ref", "plug_ref"):
        if not COMMIT.fullmatch(pins[key]):
            raise ValueError(f"{path}: {key} is not a 40-character commit")
    for key in ("kit_version", "gpui_agent_version"):
        if not VERSION.fullmatch(pins[key]):
            raise ValueError(f"{path}: {key} is not an exact x.y.z version")
    return pins


def check_cargo(pins: dict[str, str]) -> list[str]:
    errors: list[str] = []
    nsh_manifest = (ROOT / "nsh" / "Cargo.toml").read_text(encoding="utf-8")
    plug_lines = [line for line in nsh_manifest.splitlines() if "nsh-gpui-agent" in line and "rev =" in line]
    if len(plug_lines) != 5:
        errors.append(f"nsh/Cargo.toml: expected 5 plug rev lines, found {len(plug_lines)}")
    for line in plug_lines:
        if f'rev = "{pins["plug_ref"]}"' not in line:
            errors.append(f"nsh/Cargo.toml: plug rev differs from nsh/kit-pins.toml: {line.strip()}")
    for manifest in (ROOT / "Cargo.toml", ROOT / "nsh" / "Cargo.toml"):
        text = manifest.read_text(encoding="utf-8")
        for crate in ("gpui-agent", "gpui-agent-recipe"):
            for line in text.splitlines():
                if re.match(rf"{re.escape(crate)}\s*=", line):
                    want = f'version = "={pins["gpui_agent_version"]}"'
                    if want not in line:
                        errors.append(f"{manifest.relative_to(ROOT)}: {crate} differs from nsh/kit-pins.toml")
    pin_text = (ROOT / "scripts" / "impeccable.pin").read_text(encoding="utf-8")
    for key in ("GPUI_AGENT_CLI_VERSION", "GPUI_AGENT_CLI_SHA256_FOR"):
        match = re.search(rf"^{key}=([^\s#]+)", pin_text, re.MULTILINE)
        if not match or match.group(1) != pins["gpui_agent_version"]:
            errors.append(f"scripts/impeccable.pin: {key} differs from nsh/kit-pins.toml")
    return errors


def main(argv: list[str]) -> int:
    try:
        pins = read_pins()
    except ValueError as error:
        print(f"kit-pins: {error}", file=sys.stderr)
        return 2
    if len(argv) == 2 and argv[1] == "env":
        for key in KEYS:
            print(f"{ENV_NAMES[key]}={pins[key]}")
        return 0
    if len(argv) == 2 and argv[1] == "output":
        for key in KEYS:
            print(f"{key}={pins[key]}")
        return 0
    if len(argv) == 3 and argv[1] == "get" and argv[2] in KEYS:
        print(pins[argv[2]])
        return 0
    if len(argv) == 2 and argv[1] == "check":
        errors = check_cargo(pins)
        if errors:
            for error in errors:
                print(f"kit-pins: {error}", file=sys.stderr)
            return 1
        print("kit-pins: Cargo manifests and gpui-agent-cli install pin agree")
        return 0
    print("usage: kit_pins.py env|output|check|get KEY", file=sys.stderr)
    return 2


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
