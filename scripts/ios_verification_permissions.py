#!/usr/bin/env python3
"""Check the iOS verification camera text and privacy-manifest entries."""

from __future__ import annotations

import json
import plistlib
import sys
from pathlib import Path

CAMERA_PURPOSE = ("Buwiz Forms uses the camera only when you take a photo of your TIN ID, a government ID, "
                  "Form 2303 or a selfie to send for verification.")
FACE_ID_PURPOSE = "Buwiz Forms uses Face ID to unlock the app."
KIT_CAMERA_DEFAULT = "The app takes photos with the camera."
ALLOWED_IOS_USAGE_PURPOSES = {
    "NSCameraUsageDescription": CAMERA_PURPOSE,
    "NSFaceIDUsageDescription": FACE_ID_PURPOSE,
}
COLLECTED = ("NSPrivacyCollectedDataTypePhotosorVideos", "NSPrivacyCollectedDataTypeOtherUserContent")


def usage_purpose_problems(info_plist: dict, label: str) -> list[str]:
    problems = []
    for key, expected in ALLOWED_IOS_USAGE_PURPOSES.items():
        if info_plist.get(key) != expected:
            problems.append(f"{label}.{key} is not its allowed purpose sentence")
    for key in info_plist:
        if key.startswith("NS") and key.endswith("UsageDescription") and key not in ALLOWED_IOS_USAGE_PURPOSES:
            problems.append(f"{label}.{key} is not on the explicit iOS purpose-string allowlist")
    return problems


def camera_problems(config: dict) -> list[str]:
    problems = []
    ios = config.get("ios", {}).get("infoPlist", {})
    if ios.get("NSCameraUsageDescription") != CAMERA_PURPOSE:
        problems.append("nsh/nsh.json ios.infoPlist.NSCameraUsageDescription is not the verification sentence")
    if ios.get("NSCameraUsageDescription") == KIT_CAMERA_DEFAULT:
        problems.append("nsh/nsh.json still has the kit's default camera sentence")
    problems += usage_purpose_problems(ios, "nsh/nsh.json ios.infoPlist")
    macos = config.get("macos", {})
    if "NSCameraUsageDescription" in macos.get("infoPlist", {}):
        problems.append("nsh/nsh.json macos.infoPlist must not declare NSCameraUsageDescription")
    for translations in macos.get("infoPlistStrings", {}).values():
        if "NSCameraUsageDescription" in translations:
            problems.append("nsh/nsh.json macos.infoPlistStrings must not declare NSCameraUsageDescription")
    return problems


def _manifest_problems(path: Path) -> list[str]:
    try:
        with path.open("rb") as file:
            privacy = plistlib.load(file)
    except (OSError, plistlib.InvalidFileException) as error:
        return [f"{path} cannot be read as a privacy manifest: {error}"]
    entries = {entry.get("NSPrivacyCollectedDataType"): entry
               for entry in privacy.get("NSPrivacyCollectedDataTypes", [])}
    problems = []
    for collected in COLLECTED:
        entry = entries.get(collected)
        if entry is None:
            problems.append(f"assets/ios/PrivacyInfo.xcprivacy does not declare {collected}")
            continue
        if entry.get("NSPrivacyCollectedDataTypeLinked") is not True:
            problems.append(f"{collected} is not linked to the person")
        if entry.get("NSPrivacyCollectedDataTypeTracking") is not False:
            problems.append(f"{collected} is not marked as not tracking")
        if entry.get("NSPrivacyCollectedDataTypePurposes") != ["NSPrivacyCollectedDataTypePurposeAppFunctionality"]:
            problems.append(f"{collected} does not have only the AppFunctionality purpose")
    return problems


def problems(root: Path) -> list[str]:
    try:
        config = json.loads((root / "nsh/nsh.json").read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        return [f"nsh/nsh.json cannot be read: {error}"]
    return camera_problems(config) + _manifest_problems(root / "assets/ios/PrivacyInfo.xcprivacy")


def packaged_problems(app: Path) -> list[str]:
    path = app / "Info.plist"
    try:
        with path.open("rb") as file:
            plist = plistlib.load(file)
    except (OSError, plistlib.InvalidFileException) as error:
        return [f"{path} cannot be read: {error}"]
    problems = usage_purpose_problems(plist, str(path))
    if plist.get("NSCameraUsageDescription") != CAMERA_PURPOSE:
        problems.append(f"{path} does not carry the verification camera sentence")
    return problems


def main(argv: list[str] | None = None) -> int:
    args = sys.argv[1:] if argv is None else argv
    app = None
    if args[:1] == ["--app"]:
        if len(args) not in (2, 3):
            print("usage: ios_verification_permissions.py [--app APP] [ROOT]", file=sys.stderr)
            return 2
        app = Path(args[1])
        args = args[2:]
    root = Path(args[0]) if args else Path.cwd()
    found = problems(root)
    if app is not None:
        found += packaged_problems(app)
    for problem in found:
        print(f"ios_verification_permissions: {problem}", file=sys.stderr)
    if found:
        return 1
    print("ios_verification_permissions: verification camera text and privacy entries are set")
    return 0


if __name__ == "__main__":
    sys.exit(main())
