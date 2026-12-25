"""The iOS verification camera text and privacy-manifest entries."""

import json
import plistlib
import re
import tempfile
import unittest
from pathlib import Path

from scripts import ios_verification_permissions as check

ROOT = Path(__file__).resolve().parents[2]


class IosVerificationPermissionTests(unittest.TestCase):
    def test_the_repository_passes(self):
        self.assertEqual(check.problems(ROOT), [])

    def test_the_camera_purpose_is_ours_and_ios_only(self):
        config = json.loads((ROOT / "nsh/nsh.json").read_text(encoding="utf-8"))
        ios = config["ios"]["infoPlist"]
        self.assertEqual(ios["NSCameraUsageDescription"], check.CAMERA_PURPOSE)
        self.assertNotEqual(ios["NSCameraUsageDescription"], check.KIT_CAMERA_DEFAULT)
        self.assertNotIn("NSCameraUsageDescription", config["macos"]["infoPlist"])
        for translations in config["macos"].get("infoPlistStrings", {}).values():
            self.assertNotIn("NSCameraUsageDescription", translations)

    def test_the_privacy_manifest_declares_verification_content(self):
        with (ROOT / "assets/ios/PrivacyInfo.xcprivacy").open("rb") as file:
            privacy = plistlib.load(file)
        entries = {entry["NSPrivacyCollectedDataType"]: entry
                   for entry in privacy["NSPrivacyCollectedDataTypes"]}
        for collected in check.COLLECTED:
            with self.subTest(collected=collected):
                entry = entries[collected]
                self.assertIs(entry["NSPrivacyCollectedDataTypeLinked"], True)
                self.assertIs(entry["NSPrivacyCollectedDataTypeTracking"], False)
                # Apple's current purpose list has no separate fraud-prevention/security constant: its
                # AppFunctionality purpose explicitly covers preventing fraud and implementing security measures.
                self.assertEqual(entry["NSPrivacyCollectedDataTypePurposes"],
                                 ["NSPrivacyCollectedDataTypePurposeAppFunctionality"])

    def test_the_app_privacy_sheet_names_the_manifests_types_and_their_lines(self):
        """docs/stores/apple/privacy-answers.md has one row for each collected type, and each row cites its lines."""
        manifest = ROOT / "assets/ios/PrivacyInfo.xcprivacy"
        with manifest.open("rb") as file:
            collected = [entry["NSPrivacyCollectedDataType"] for entry in plistlib.load(file)["NSPrivacyCollectedDataTypes"]]
        lines = [line.strip() for line in manifest.read_text(encoding="utf-8").splitlines()]
        sheet = (ROOT / "docs/stores/apple/privacy-answers.md").read_text(encoding="utf-8")
        table = sheet.split("## Data types", 1)[1].split("\n## ", 1)[0]
        rows = re.findall(r"^\| ([^|]+?)(?: — [^|]*)? \| App Functionality \| Yes \| No \| "
                          r"`assets/ios/PrivacyInfo\.xcprivacy:(\d+)-(\d+)` \|$", table, re.MULTILINE)
        # Apple writes "PhotosorVideos" and "EmailsOrTextMessages", so the names meet in lower case.
        spelled = {kind.lower(): kind for kind in collected}
        named = [spelled.get("nsprivacycollecteddatatype" + name.replace(" ", "").lower(), name) for name, _, _ in rows]
        self.assertEqual(sorted(named), sorted(collected))
        for name, (_, first, last) in zip(named, rows):
            with self.subTest(collected=name):
                block = lines[int(first) - 1:int(last)]
                self.assertEqual((block[0], block[2], block[-1]), ("<dict>", f"<string>{name}</string>", "</dict>"))

    def test_a_changed_or_macos_camera_sentence_fails(self):
        config = json.loads((ROOT / "nsh/nsh.json").read_text(encoding="utf-8"))
        config["ios"]["infoPlist"]["NSCameraUsageDescription"] = check.KIT_CAMERA_DEFAULT
        self.assertTrue(any("kit's default" in problem for problem in check.camera_problems(config)))
        config = json.loads((ROOT / "nsh/nsh.json").read_text(encoding="utf-8"))
        config["macos"]["infoPlist"]["NSCameraUsageDescription"] = check.CAMERA_PURPOSE
        self.assertTrue(any("macos.infoPlist" in problem for problem in check.camera_problems(config)))

    def test_ios_usage_purpose_strings_are_allowlisted(self):
        config = json.loads((ROOT / "nsh/nsh.json").read_text(encoding="utf-8"))
        config["ios"]["infoPlist"]["NSPhotoLibraryUsageDescription"] = "photos"
        self.assertTrue(any("explicit iOS purpose-string allowlist" in problem
                            for problem in check.camera_problems(config)))
        config = json.loads((ROOT / "nsh/nsh.json").read_text(encoding="utf-8"))
        config["ios"]["infoPlist"]["NSFaceIDUsageDescription"] = "unlock"
        self.assertTrue(any("NSFaceIDUsageDescription" in problem
                            for problem in check.camera_problems(config)))

    def test_the_packaged_info_plist_check(self):
        with tempfile.TemporaryDirectory() as folder:
            app = Path(folder)
            allowed = {
                "NSCameraUsageDescription": check.CAMERA_PURPOSE,
                "NSFaceIDUsageDescription": check.FACE_ID_PURPOSE,
            }
            with (app / "Info.plist").open("wb") as file:
                plistlib.dump(allowed, file)
            self.assertEqual(check.packaged_problems(app), [])
            with (app / "Info.plist").open("wb") as file:
                plistlib.dump({"NSCameraUsageDescription": check.KIT_CAMERA_DEFAULT}, file)
            self.assertTrue(any("verification camera sentence" in problem
                                for problem in check.packaged_problems(app)))
            with (app / "Info.plist").open("wb") as file:
                plistlib.dump({**allowed, "NSPhotoLibraryUsageDescription": "photos"}, file)
            self.assertTrue(any("allowlist" in problem for problem in check.packaged_problems(app)))

    def test_the_packaged_check_accepts_the_build_command_shape(self):
        with tempfile.TemporaryDirectory() as folder:
            app = Path(folder)
            with (app / "Info.plist").open("wb") as file:
                plistlib.dump({"NSCameraUsageDescription": check.CAMERA_PURPOSE,
                               "NSFaceIDUsageDescription": check.FACE_ID_PURPOSE}, file)
            self.assertEqual(check.main(["--app", str(app), str(ROOT)]), 0)

    def test_the_ios_store_build_runs_the_check_before_and_after_packaging(self):
        justfile = (ROOT / "justfile").read_text(encoding="utf-8")
        recipe = justfile.split("ios-appstore:", 1)[1]
        source_check = recipe.index('ios_verification_permissions.py" "$root"')
        package = recipe.index("nsh package --target ios")
        packaged_check = recipe.index('ios_verification_permissions.py" --app')
        self.assertLess(source_check, package)
        self.assertLess(package, packaged_check)


if __name__ == "__main__":
    unittest.main()
