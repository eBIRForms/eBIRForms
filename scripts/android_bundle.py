#!/usr/bin/env python3
"""The Google Play bundle: check what `nsh package --format aab` built, and ready it for the upload key.

    android_bundle.py check BUNDLE --package ID --version-code N --target-sdk N
        Reads the bundle's manifest (base/manifest/AndroidManifest.xml, aapt2's protobuf form) and fails unless the
        package, versionCode and targetSdkVersion are the ones given, backup is off (allowBackup="false" and data
        extraction rules), the app is not debuggable, and the native code is for phones only (arm64-v8a, armeabi-v7a).

    android_bundle.py prepare BUNDLE OUT
        Writes OUT: the same bundle without its signature (`nsh package` always signs, with the Android debug key when
        it has no keystore) and without the updater's source (`nsh/assets/nsh-updater.json`: Google Play updates the
        app, and the updater never starts on a phone). OUT is what the owner signs with the upload key.

Standard library only: no protobuf package, no bundletool.
"""

from __future__ import annotations

import argparse
import sys
import zipfile
from pathlib import Path

MANIFEST = "base/manifest/AndroidManifest.xml"
ANDROID_NS = "http://schemas.android.com/apk/res/android"
UPDATER_ASSET = "base/assets/nsh/assets/nsh-updater.json"
PHONE_ABIS = {"arm64-v8a", "armeabi-v7a"}
# The permissions the store listing and its Data safety answers are written for. A bundle that asks for another (a
# microphone switched on in nsh.json, USE_BIOMETRIC once fingerprint unlock is in, or the CAMERA permission) needs
# both brought up to date first, and then this list. Verification photos use the camera app through IMAGE_CAPTURE,
# which is an intent query below, never the CAMERA permission.
STORE_PERMISSIONS = {"android.permission.INTERNET", "android.permission.POST_NOTIFICATIONS",
                     # The kit's runtime reads the default network's state in every view (nsh #2875); a normal
                     # install-time permission, no prompt, nothing collected. The owner's decision, 2026-12-08.
                     "android.permission.ACCESS_NETWORK_STATE"}
# The only package-visibility intent queries a store bundle may carry: the kit's text actions (PROCESS_TEXT, text/plain)
# and the camera app's photo capture (IMAGE_CAPTURE, no data filter). Android 11 hides other apps' activities without
# them; they ask for no permission and collect nothing themselves.
STORE_INTENT_QUERIES = {"android.intent.action.PROCESS_TEXT": {"text/plain"},
                        "android.media.action.IMAGE_CAPTURE": set()}
# The kit keeps the receivers it registers at run time to the app before Android 13 with a permission the app
# defines itself (nsh #3522): allowed only by its exact name for the bundle's own application id, and only when the
# manifest defines it at protection level signature — never another package's, never a weaker level.
RECEIVER_PERMISSION_SUFFIX = ".DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION"
# What the app's library must say about itself, read from its bytes: the only check a build setting cannot fool. A
# release build resolves the production addresses (bir_core::cloud_account, PRODUCTION_SERVER_URL and
# PRODUCTION_ACCOUNT_URL). A debug build, or one built with debug assertions, resolves the development server and
# carries the standard library's precondition checks; a library that honours the development list carries
# nsh/src/dev_env.rs's SENTINEL_TEXT, which nothing else names (a release built with BUWIZ_ANDROID_DEV=1 has the
# production addresses and no development server, so only that tells it apart). Every marker must be absent from a
# real release library: the Linux verification build's is the control (docs/platforms/android.md).
DEV_LIST_SENTINEL = b"nsh-dev-env:development-list-compiled-in"
RELEASE_MARKERS = (b"https://api.buwiz.com", b"https://account.buwiz.com")
DEBUG_MARKERS = (
    b"http://localhost:3008",            # bir_core::cloud_account::DEV_SERVER_URL, chosen at compile time
    DEV_LIST_SENTINEL,                   # the development list compiled in (nsh/src/dev_env.rs)
    b"unsafe precondition(s) violated",  # the standard library's checks under debug assertions
)
# The release profile makes libnsh.so 177,047,640 bytes on arm64-v8a and 159,015,872 on armeabi-v7a (1.0.3, 2026-12-25):
# 98,944,163 of them are the 44 print sheets (sheets/*.json), the rest about 78 MB and 60 MB. With Cargo's defaults, when
# the profile does not reach the build, that rest is about 113 MB and 83 MB (worked out from the sizes of 2026-11-28), so
# the library is about 212 MB and 182 MB. Raise a ceiling when the app grows, with a build that shows the profile did
# reach it.
LIBRARY_CEILING = {"arm64-v8a": 190_000_000, "armeabi-v7a": 170_000_000}
LIBRARY = "libnsh.so"
# A Google OAuth client id (GOOGLE_CLIENT_ID, compiled in by option_env! for Gmail Connect) ends so; no source names it.
# Store builds ship without Gmail Connect unless the owner turns it on (STORE_GMAIL=1, `check --gmail`).
GOOGLE_CLIENT_MARKER = b".apps.googleusercontent.com"


class BundleError(Exception):
    pass


# ---- protobuf wire format, as much as aapt2's XmlNode needs (frameworks/base/tools/aapt2/Resources.proto)


def _varint(data: bytes, at: int) -> tuple[int, int]:
    value = shift = 0
    while True:
        if at >= len(data):
            raise BundleError("truncated protobuf varint")
        byte = data[at]
        at += 1
        value |= (byte & 0x7F) << shift
        if byte < 0x80:
            return value, at
        shift += 7


def _fields(data: bytes):
    """(field number, value) for each field; value is bytes for length-delimited fields, int for varints."""
    at = 0
    while at < len(data):
        key, at = _varint(data, at)
        number, wire = key >> 3, key & 7
        if wire == 0:
            value, at = _varint(data, at)
        elif wire == 2:
            length, at = _varint(data, at)
            value, at = data[at : at + length], at + length
        elif wire == 1:
            value, at = data[at : at + 8], at + 8
        elif wire == 5:
            value, at = data[at : at + 4], at + 4
        else:
            raise BundleError(f"unsupported protobuf wire type {wire}")
        yield number, value


class Element:
    """One XML element of the manifest: its name, its attributes by (namespace, name), its child elements."""

    def __init__(self, name: str, attributes: dict[tuple[str, str], str], children: list[Element]):
        self.name = name
        self.attributes = attributes
        self.children = children

    def get(self, name: str, namespace: str = ANDROID_NS) -> str | None:
        return self.attributes.get((namespace, name))

    def find(self, name: str) -> list[Element]:
        return [child for child in self.children if child.name == name]


def _attribute(data: bytes) -> tuple[tuple[str, str], str]:
    namespace = name = value = ""
    for number, field in _fields(data):
        if number == 1:
            namespace = field.decode()
        elif number == 2:
            name = field.decode()
        elif number == 3:
            value = field.decode()
    return (namespace, name), value


def _element(data: bytes) -> Element:
    name = ""
    attributes: dict[tuple[str, str], str] = {}
    children: list[Element] = []
    for number, field in _fields(data):
        if number == 3:
            name = field.decode()
        elif number == 4:
            key, value = _attribute(field)
            attributes[key] = value
        elif number == 5:
            child = _node(field)
            if child is not None:
                children.append(child)
    return Element(name, attributes, children)


def _node(data: bytes) -> Element | None:
    """An XmlNode: an element (field 1) or text (field 2, which manifests do not use)."""
    for number, field in _fields(data):
        if number == 1:
            return _element(field)
    return None


def read_manifest(data: bytes) -> Element:
    root = _node(data)
    if root is None or root.name != "manifest":
        raise BundleError("the bundle's manifest has no <manifest> element")
    return root


# ---- the two commands


def check(bundle: Path, package: str, version_code: int, target_sdk: int, gmail: bool = False) -> list[str]:
    """What is wrong with `bundle` for a Google Play upload (empty: nothing)."""
    with zipfile.ZipFile(bundle) as zf:
        names = zf.namelist()
        if MANIFEST not in names:
            return [f"no {MANIFEST}: not an Android App Bundle"]
        manifest = read_manifest(zf.read(MANIFEST))
    problems = []
    found = manifest.get("package", "") or ""
    if found != package:
        problems.append(f"package is {found!r}, expected {package!r}")
    if manifest.get("versionCode") != str(version_code):
        problems.append(f"versionCode is {manifest.get('versionCode')!r}, expected {version_code}")
    sdk = manifest.find("uses-sdk")
    target = sdk[0].get("targetSdkVersion") if sdk else None
    if target != str(target_sdk):
        problems.append(f"targetSdkVersion is {target!r}, expected {target_sdk}")
    applications = manifest.find("application")
    if len(applications) != 1:
        problems.append(f"{len(applications)} <application> elements, expected 1")
    else:
        app = applications[0]
        if app.get("allowBackup") != "false":
            problems.append(f'allowBackup is {app.get("allowBackup")!r}, expected "false" (nsh.json android.allowBackup)')
        if not (app.get("dataExtractionRules") or "").startswith("@"):
            problems.append("no dataExtractionRules: Android 12 and later would still move the app's data to a new device")
        if app.get("debuggable") not in (None, "false"):
            problems.append("the app is debuggable")
    asked = {element.get("name") for tag in ("uses-permission", "uses-permission-sdk-23") for element in manifest.find(tag)}
    receiver = package + RECEIVER_PERMISSION_SUFFIX
    if not asked <= STORE_PERMISSIONS | {receiver}:
        problems.append(f"permissions {sorted(p or '?' for p in asked - STORE_PERMISSIONS - {receiver})} are not among "
                        "the ones the store listing declares (STORE_PERMISSIONS)")
    # Every package-visibility query is validated in the same way. Only the two exact intent shapes above may be
    # asked about: a new action, a package query, a missing action, or a changed data filter all fail here.
    for queries in manifest.find("queries"):
        for query in queries.children:
            if query.name != "intent":
                problems.append(f"<queries><{query.name}> is not one of the store's intent queries")
                continue
            actions = query.find("action")
            action = actions[0].get("name") if len(actions) == 1 else None
            data = query.find("data")
            mime_type_attribute = {(ANDROID_NS, "mimeType")}
            wrong_data_attributes = any(set(element.attributes) != mime_type_attribute for element in data)
            mime_types = {element.get("mimeType") for element in data}
            extra = [element.name for element in query.children if element.name not in {"action", "data"}]
            if (action not in STORE_INTENT_QUERIES or len(actions) != 1 or extra or wrong_data_attributes or
                    mime_types != STORE_INTENT_QUERIES.get(action, set())):
                if len(actions) == 1:
                    shown = action
                else:
                    action_names = [element.get("name") or "<unnamed>" for element in actions]
                    shown = f"{len(actions)} actions ({', '.join(action_names) or 'no names'})"
                    if not actions:
                        shown = "no action: " + shown
                problems.append(f"intent query {shown} is not one of the store's PROCESS_TEXT and IMAGE_CAPTURE queries")

    # Every permission the manifest DEFINES is validated, requested or not: the only definition allowed at all is
    # the app's own receiver permission, at exactly signature — a weaker or foreign definition protects nothing and
    # misleads the review.
    definitions = manifest.find("permission")
    for element in definitions:
        if element.get("name") != receiver:
            problems.append(f"the manifest defines permission {element.get('name')!r}: the only definition a store "
                            f"bundle may carry is {receiver}")
    own = [element for element in definitions if element.get("name") == receiver]
    if any(element.get("protectionLevel") != "signature" for element in own):
        problems.append(f"{receiver} is not defined at protection level signature: the app's own receivers would "
                        "not be the app's alone")
    if receiver in asked and not own:
        problems.append(f"{receiver} is asked for but the manifest does not define it: the receivers it protects "
                        "would throw on Android 12 and below")
    abis = {name.split("/")[2] for name in names if name.startswith("base/lib/") and name.count("/") >= 3}
    if not abis:
        problems.append("no native code under base/lib/")
    elif not abis <= PHONE_ABIS:
        problems.append(f"native code for {sorted(abis - PHONE_ABIS)}: a store bundle has phone ABIs only")
    if UPDATER_ASSET in names:
        problems.append(f"{UPDATER_ASSET} is still in the bundle: run `prepare`")
    with zipfile.ZipFile(bundle) as zf:
        for abi in sorted(abis & PHONE_ABIS):
            name = f"base/lib/{abi}/{LIBRARY}"
            if name not in names:
                problems.append(f"no {name}")
                continue
            problems += library_problems(abi, zf.getinfo(name).file_size, zf.read(name), gmail)
    return problems


def library_problems(abi: str, size: int, data: bytes, gmail: bool = False) -> list[str]:
    """What the app's library for `abi` says it is not: a release build with the production addresses, and a Google
    client compiled in exactly when `gmail` says so."""
    problems = []
    if gmail and GOOGLE_CLIENT_MARKER not in data:
        problems.append(f"{abi} {LIBRARY} has no Google client id: Gmail Connect was asked for (STORE_GMAIL=1)")
    if not gmail and GOOGLE_CLIENT_MARKER in data:
        problems.append(f"{abi} {LIBRARY} has a Google client id compiled in: store builds ship without Gmail Connect "
                        "unless STORE_GMAIL=1")
    for marker in RELEASE_MARKERS:
        if marker not in data:
            problems.append(f"{abi} {LIBRARY} lacks {marker.decode()}: not a release build's addresses")
    for marker in DEBUG_MARKERS:
        if marker in data:
            problems.append(f"{abi} {LIBRARY} contains {marker.decode()!r}: a debug or development build")
    ceiling = LIBRARY_CEILING.get(abi)
    if ceiling is not None and size > ceiling:
        problems.append(f"{abi} {LIBRARY} is {size:,} bytes, over {ceiling:,}: the release profile did not reach the "
                        "build")
    return problems


def prepare(bundle: Path, out: Path) -> int:
    """Copies `bundle` to `out` without its signature and the updater's source; answers how many entries went."""
    if out.resolve() == bundle.resolve():
        raise BundleError("OUT must be another file than BUNDLE")
    dropped = 0
    with zipfile.ZipFile(bundle) as zin, zipfile.ZipFile(out, "w") as zout:
        for info in zin.infolist():
            if info.filename.startswith("META-INF/") or info.filename == UPDATER_ASSET:
                dropped += 1
                continue
            # The entry as it was, compressed or stored: Google Play reads the bundle's own choices.
            zout.writestr(info, zin.read(info.filename), compress_type=info.compress_type)
    return dropped


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    c = sub.add_parser("check")
    c.add_argument("bundle", type=Path)
    c.add_argument("--package", required=True)
    c.add_argument("--version-code", type=int, required=True)
    c.add_argument("--target-sdk", type=int, required=True)
    c.add_argument("--gmail", action="store_true", help="the bundle must carry the Google client (STORE_GMAIL=1)")
    lib = sub.add_parser("library", help="check one app library file (a positive control: a debug build's must fail)")
    lib.add_argument("abi")
    lib.add_argument("file", type=Path)
    lib.add_argument("--gmail", action="store_true")
    p = sub.add_parser("prepare")
    p.add_argument("bundle", type=Path)
    p.add_argument("out", type=Path)
    args = parser.parse_args(argv)
    try:
        if args.command == "library":
            data = args.file.read_bytes()
            problems = library_problems(args.abi, len(data), data, args.gmail)
            for problem in problems:
                print(f"android_bundle: {problem}", file=sys.stderr)
            if not problems:
                print(f"android_bundle: {args.file} is a release build ({args.abi}, {len(data):,} bytes)")
            return 1 if problems else 0
        if args.command == "prepare":
            dropped = prepare(args.bundle, args.out)
            print(f"android_bundle: {args.out} (left out {dropped} entries: the signature and the updater's source)")
            return 0
        problems = check(args.bundle, args.package, args.version_code, args.target_sdk, args.gmail)
    except (BundleError, zipfile.BadZipFile, OSError) as error:
        print(f"android_bundle: {error}", file=sys.stderr)
        return 1
    for problem in problems:
        print(f"android_bundle: {problem}", file=sys.stderr)
    if problems:
        return 1
    print(f"android_bundle: {args.bundle} is {args.package}, versionCode {args.version_code}, target API {args.target_sdk}, "
          f"backup off, release library, Gmail Connect {'on' if args.gmail else 'off'}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
