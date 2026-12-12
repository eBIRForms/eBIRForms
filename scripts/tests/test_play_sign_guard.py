"""scripts/play_sign_guard.py: only a bundle whose check passes may be signed."""

import io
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

    def test_the_gmail_rule_is_the_bundles_own(self):
        with tempfile.TemporaryDirectory() as tmp:
            bundle = Path(tmp) / "eBIRForms-Android-1.0.0-27.aab"
            # A bundle without the client signs without STORE_GMAIL in the caller's environment.
            write_unsigned_ready_bundle(bundle)
            self.assertEqual(sign.guard(bundle), [])
            self.assertFalse(sign.carries_gmail(bundle))
            # A bundle carrying the client signs too: the check reads the Gmail half from the bundle itself,
            # so plain `just play-sign` after `STORE_GMAIL=1 just play-bundle` does not refuse it.
            write_unsigned_ready_bundle(bundle, library=RELEASE_LIBRARY + b"x.apps.googleusercontent.com\0")
            self.assertTrue(sign.carries_gmail(bundle))
            self.assertEqual(sign.guard(bundle), [])


class StageTests(unittest.TestCase):
    """The check-then-sign race is closed by signing a private copy, never the original path again."""

    def stage(self, bundle):
        import io, contextlib
        out = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
            code = sign.main(["stage", str(bundle)])
        return code, out.getvalue().strip()

    def test_stage_copies_into_a_private_dir_and_checks_the_copy(self):
        with tempfile.TemporaryDirectory() as tmp:
            bundle = Path(tmp) / "eBIRForms-Android-1.0.0-27.aab"
            write_unsigned_ready_bundle(bundle)
            code, line = self.stage(bundle)
            self.assertEqual(code, 0)
            copy, sha = line.rsplit(" ", 1)
            copy = Path(copy)
            self.assertTrue(copy.is_file())
            self.assertNotEqual(copy.parent, Path(tmp))
            if sys.platform != "win32":  # Windows has no such mode bits; mkdtemp is still private there by ACL
                self.assertEqual(oct(copy.parent.stat().st_mode & 0o777), "0o700")
            import hashlib
            self.assertEqual(hashlib.sha256(copy.read_bytes()).hexdigest(), sha)

    def test_a_bundle_swapped_after_staging_does_not_change_what_is_signed(self):
        with tempfile.TemporaryDirectory() as tmp:
            bundle = Path(tmp) / "eBIRForms-Android-1.0.0-27.aab"
            write_unsigned_ready_bundle(bundle)
            code, line = self.stage(bundle)
            self.assertEqual(code, 0)
            copy, sha = line.rsplit(" ", 1)
            original_bytes = Path(copy).read_bytes()
            # A concurrent play-bundle recreates the original path: the staged copy is untouched.
            bundle.write_bytes(b"replaced entirely")
            self.assertEqual(Path(copy).read_bytes(), original_bytes)

    def test_a_copy_altered_before_signing_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            bundle = Path(tmp) / "eBIRForms-Android-1.0.0-27.aab"
            write_unsigned_ready_bundle(bundle)
            code, line = self.stage(bundle)
            copy, sha = line.rsplit(" ", 1)
            with open(copy, "ab") as fh:
                fh.write(b"tampered")
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(sign.main(["verify", copy, sha]), 1)

    def test_verify_passes_an_untouched_copy(self):
        with tempfile.TemporaryDirectory() as tmp:
            bundle = Path(tmp) / "eBIRForms-Android-1.0.0-27.aab"
            write_unsigned_ready_bundle(bundle)
            code, line = self.stage(bundle)
            copy, sha = line.rsplit(" ", 1)
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(sign.main(["verify", copy, sha]), 0)

    def test_a_refused_bundle_is_not_staged(self):
        with tempfile.TemporaryDirectory() as tmp:
            bundle = Path(tmp) / "eBIRForms-Android-1.0.0-27-refused.aab"
            write_unsigned_ready_bundle(bundle)
            code, line = self.stage(bundle)
            self.assertEqual(code, 1)
            self.assertEqual(line, "")

    def test_the_recipe_verifies_the_copy_immediately_before_jarsigner_reads_it(self):
        import re
        text = (Path(__file__).resolve().parents[2] / "justfile").read_text(encoding="utf-8")
        match = re.search(r"(?m)^play-sign(?= |:)", text)
        body = text[match.start():]
        end = re.search(r"(?m)^\n(?=\S)", body)
        body = body[:end.start() + 1] if end else body
        self.assertIn("play_sign_guard.py stage", body)
        verify = body.index("play_sign_guard.py verify")
        sign = body.index('jarsigner" -sigalg')
        self.assertLess(verify, sign)
        # the original path is never read after the copy: jarsigner signs the staged copy in the temp dir
        self.assertNotIn('cp "$AAB" "$SIGNED"', body)
        between = body[verify:sign]
        self.assertNotIn("cp ", between)


import contextlib
if __name__ == "__main__":
    unittest.main()
