"""The iOS verification camera text and privacy-manifest entries."""

import json
import plistlib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CAMERA_PURPOSE = ("Buwiz Forms uses the camera only when you take a photo of your TIN ID, a government ID, "
                  "Form 2303 or a selfie to send for verification.")
KIT_CAMERA_DEFAULT = "The app takes photos with the camera."
# The App Store Connect privacy answers and the Play Data safety answers are kept in step with these declarations by hand, in the store answer sheets outside this repo.


class IosVerificationPermissionTests(unittest.TestCase):
    def test_the_camera_purpose_is_ours_and_ios_only(self):
        config = json.loads((ROOT / "nsh/nsh.json").read_text(encoding="utf-8"))
        ios = config["ios"]["infoPlist"]
        self.assertEqual(ios["NSCameraUsageDescription"], CAMERA_PURPOSE)
        self.assertNotEqual(ios["NSCameraUsageDescription"], KIT_CAMERA_DEFAULT)
        self.assertNotIn("NSCameraUsageDescription", config["macos"]["infoPlist"])
        for translations in config["macos"].get("infoPlistStrings", {}).values():
            self.assertNotIn("NSCameraUsageDescription", translations)

    def test_the_privacy_manifest_declares_verification_content(self):
        with (ROOT / "assets/ios/PrivacyInfo.xcprivacy").open("rb") as file:
            privacy = plistlib.load(file)
        entries = {entry["NSPrivacyCollectedDataType"]: entry
                   for entry in privacy["NSPrivacyCollectedDataTypes"]}
        for collected in ("NSPrivacyCollectedDataTypePhotosorVideos", "NSPrivacyCollectedDataTypeOtherUserContent"):
            with self.subTest(collected=collected):
                entry = entries[collected]
                self.assertIs(entry["NSPrivacyCollectedDataTypeLinked"], True)
                self.assertIs(entry["NSPrivacyCollectedDataTypeTracking"], False)
                # Apple's current purpose list has no separate fraud-prevention/security constant: its
                # AppFunctionality purpose explicitly covers preventing fraud and implementing security measures.
                self.assertEqual(entry["NSPrivacyCollectedDataTypePurposes"],
                                 ["NSPrivacyCollectedDataTypePurposeAppFunctionality"])


if __name__ == "__main__":
    unittest.main()
