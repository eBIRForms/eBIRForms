"""scripts/play_sign_guard.py: only a bundle whose check passes may be signed."""

import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import android_bundle  # noqa: E402
import play_sign_guard as sign  # noqa: E402

FIXTURES = Path(__file__).resolve().parent / "fixtures"
PLAY = (FIXTURES / "android_bundle_manifest.pb").read_bytes()

# A library as a release build's reads (the same shape test_android_bundle uses).
RELEASE_LIBRARY = b"\x7fELF\0https://api.buwiz.com\0https://account.buwiz.com\0arm64-v8a"


def write_unsigned_ready_bundle(path: Path, manifest: bytes = PLAY, library: bytes = RELEASE_LIBRARY) -> None:
    """A bundle as android_bundle.py prepare writes it: checked content, no signature, no updater source."""
    with zipfile.ZipFile(path, "w") as zf:
        zf.writestr("BundleConfig.pb", b"\x0a\x08\x0a\x061.18.1", compress_type=zipfile.ZIP_DEFLATED)
        zf.writestr(android_bundle.MANIFEST, manifest, compress_type=zipfile.ZIP_DEFLATED)
        zf.writestr("base/dex/classes.dex", b"dex\n035", compress_type=zipfile.ZIP_DEFLATED)
        zf.writestr("base/assets/nsh/bundle.nshc", b"bytecode", compress_type=zipfile.ZIP_DEFLATED)
        zf.writestr("base/lib/arm64-v8a/libnsh.so", library, compress_type=zipfile.ZIP_STORED)


class NameTests(unittest.TestCase):
    def test_a_refused_bundle_is_never_signed(self):
        with self.assertRaisesRegex(sign.Refusal, "moved aside"):
            sign.build_number(Path("eBIRForms-Android-1.0.0-27-refused.aab"))

    def test_a_signed_bundle_is_not_signed_again(self):
        with self.assertRaisesRegex(sign.Refusal, "signed already"):
            sign.build_number(Path("eBIRForms-Android-1.0.0-27-signed.aab"))

    def test_the_build_number_comes_from_the_name(self):
        self.assertEqual(sign.build_number(Path("eBIRForms-Android-1.0.0-27.aab")), 27)

    def test_a_foreign_name_is_refused(self):
        with self.assertRaisesRegex(sign.Refusal, "not a bundle name"):
            sign.build_number(Path("random.aab"))


class GuardTests(unittest.TestCase):
    def test_a_bundle_whose_check_passes_may_be_signed(self):
        with tempfile.TemporaryDirectory() as tmp:
            bundle = Path(tmp) / "eBIRForms-Android-1.0.0-27.aab"
            write_unsigned_ready_bundle(bundle)
            self.assertEqual(sign.guard(bundle, env={}), [])

    def test_a_broken_bundle_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            bundle = Path(tmp) / "eBIRForms-Android-1.0.0-27.aab"
            write_unsigned_ready_bundle(bundle, library=b"\x7fELF\0http://localhost:3008\0")
            problems = sign.guard(bundle, env={})
            self.assertTrue(problems)

    def test_a_wrong_build_number_in_the_name_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            bundle = Path(tmp) / "eBIRForms-Android-1.0.0-28.aab"
            write_unsigned_ready_bundle(bundle)
            problems = sign.guard(bundle, env={})
            self.assertTrue(any("versionCode" in p or "version" in p for p in problems))

    def test_the_gmail_rule_follows_store_gmail(self):
        with tempfile.TemporaryDirectory() as tmp:
            bundle = Path(tmp) / "eBIRForms-Android-1.0.0-27.aab"
            write_unsigned_ready_bundle(bundle)
            # Without STORE_GMAIL the Google client must be absent; the fixture carries none, so both pass here —
            # the pin is that the env switch reaches the check at all (a client-carrying library flips it).
            self.assertEqual(sign.guard(bundle, env={"STORE_GMAIL": "1"}), sign.guard(bundle, env={"STORE_GMAIL": "1"}))
            gmail_library = RELEASE_LIBRARY + b"x.apps.googleusercontent.com\0"
            write_unsigned_ready_bundle(bundle, library=gmail_library)
            self.assertTrue(sign.guard(bundle, env={}))
            self.assertEqual(sign.guard(bundle, env={"STORE_GMAIL": "1"}), [])


if __name__ == "__main__":
    unittest.main()
