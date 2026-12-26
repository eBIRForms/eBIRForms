from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
WORKFLOW_PATH = REPOSITORY_ROOT / ".github/workflows/release.yml"
LINUX_RELEASE_WORKFLOW_PATH = REPOSITORY_ROOT / ".github/workflows/release-linux.yml"
WINDOWS_RELEASE_WORKFLOW_PATH = REPOSITORY_ROOT / ".github/workflows/release-windows.yml"
MACOS_WORKFLOW_PATH = REPOSITORY_ROOT / ".github/workflows/release-macos.yml"
MACOS_PACKAGE_SCRIPT_PATH = REPOSITORY_ROOT / "scripts/package_macos_release.sh"
CI_WORKFLOW_PATH = REPOSITORY_ROOT / ".github/workflows/ci.yml"
LINUX_BUILD_SCRIPT_PATH = REPOSITORY_ROOT / "packaging/linux/build-packages.sh"
LINUX_SMOKE_SCRIPT_PATH = REPOSITORY_ROOT / "packaging/linux/smoke-test.sh"
LINUX_INSTALL_SCRIPT_PATH = REPOSITORY_ROOT / "packaging/linux/install-linux.sh"
JUSTFILE_PATH = REPOSITORY_ROOT / "justfile"
LINUX_SETUP_PATH = REPOSITORY_ROOT / "scripts/setup-linux.sh"
WINDOWS_SETUP_PATH = REPOSITORY_ROOT / "scripts/setup-windows.ps1"
FINAL_SETUP_AUDIT_PATH = REPOSITORY_ROOT / "scripts/audit_final_setup.ps1"
PACKAGE_MSIX_PATH = REPOSITORY_ROOT / "scripts/package_msix.ps1"
NSH_WINDOWS_PACKAGE_PATH = REPOSITORY_ROOT / "scripts/package_nsh_windows.ps1"
SMOKE_MSIX_PATH = REPOSITORY_ROOT / "scripts/smoke_msix.ps1"
NSH_CARGO_PATH = REPOSITORY_ROOT / "nsh/Cargo.toml"


class ReleaseWorkflowPolicyTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.workflow = WORKFLOW_PATH.read_text(encoding="utf-8")
        cls.linux_release_workflow = LINUX_RELEASE_WORKFLOW_PATH.read_text(encoding="utf-8")
        cls.windows_workflow = WINDOWS_RELEASE_WORKFLOW_PATH.read_text(encoding="utf-8")
        cls.macos_workflow = MACOS_WORKFLOW_PATH.read_text(encoding="utf-8")
        cls.macos_package_script = MACOS_PACKAGE_SCRIPT_PATH.read_text(
            encoding="utf-8"
        )
        cls.ci_workflow = CI_WORKFLOW_PATH.read_text(encoding="utf-8")
        cls.linux_build_script = LINUX_BUILD_SCRIPT_PATH.read_text(encoding="utf-8")
        cls.linux_smoke_script = LINUX_SMOKE_SCRIPT_PATH.read_text(encoding="utf-8")
        cls.linux_install_script = LINUX_INSTALL_SCRIPT_PATH.read_text(encoding="utf-8")
        cls.justfile = JUSTFILE_PATH.read_text(encoding="utf-8")
        cls.linux_setup = LINUX_SETUP_PATH.read_text(encoding="utf-8")
        cls.windows_setup = WINDOWS_SETUP_PATH.read_text(encoding="utf-8")
        cls.final_setup_audit = FINAL_SETUP_AUDIT_PATH.read_text(encoding="utf-8")
        cls.package_msix = PACKAGE_MSIX_PATH.read_text(encoding="utf-8")
        cls.nsh_windows_package = NSH_WINDOWS_PACKAGE_PATH.read_text(encoding="utf-8")
        cls.smoke_msix = SMOKE_MSIX_PATH.read_text(encoding="utf-8")
        cls.nsh_cargo = NSH_CARGO_PATH.read_text(encoding="utf-8")

    def job(self, name: str, workflow: str | None = None) -> str:
        match = re.search(
            rf"(?ms)^  {re.escape(name)}:\n(.*?)(?=^  [a-z][a-z0-9-]*:\n|\Z)",
            self.workflow if workflow is None else workflow,
        )
        self.assertIsNotNone(match, f"missing release job: {name}")
        return match.group(0) if match is not None else ""

    def windows_job(self, name: str) -> str:
        match = re.search(
            rf"(?ms)^  {re.escape(name)}:\n(.*?)(?=^  [a-z][a-z0-9-]*:\n|\Z)",
            self.windows_workflow,
        )
        self.assertIsNotNone(match, f"missing Windows release job: {name}")
        return match.group(0) if match is not None else ""

    def assert_preflight_gates(self, workflow: str) -> None:
        preflight = self.job("preflight", workflow)
        self.assertIn('git rev-parse "refs/tags/$GITHUB_REF_NAME^{commit}"', preflight)
        self.assertIn('= "$GITHUB_SHA"', preflight)
        self.assertIn(
            "git ls-files --error-unmatch Cargo.lock package-lock.json",
            preflight,
        )
        self.assertIn(r"^v[0-9]+\.[0-9]+\.[0-9]+$", preflight)
        self.assertIn('TAG_VERSION="${GITHUB_REF_NAME#v}"', preflight)
        variable = "NSH_VERSION" if workflow == self.workflow else "CARGO_VERSION"
        self.assertIn(f'"$TAG_VERSION" != "${variable}"', preflight)
        for required_gate in (
            "cargo fmt --all -- --check",
            "cargo clippy --locked --workspace -- -D warnings",
            "cargo test --locked --workspace",
            "python -m unittest discover -s scripts/tests -v",
            "python3 scripts/audit_no_legacy.py",
        ):
            self.assertIn(required_gate, preflight)

    def test_nsh_signed_updates_and_dispatch_safety(self) -> None:
        self.assertIn("workflow_dispatch:", self.workflow)
        self.assertIn("nsh/nsh.json", self.job("preflight"))
        self.assertIn("github.event_name == 'push'", self.job("release"))
        for workflow, job in ((self.workflow, "release"), (self.macos_workflow, "publish")):
            publish = self.job(job, workflow)
            self.assertIn("secrets.NSH_UPDATE_KEY", publish)
            self.assertIn("./.github/actions/kit-pins", publish)
            self.assertIn("${{ steps.kit-pins.outputs.kit_repository }}", publish)
            self.assertIn("${{ steps.kit-pins.outputs.kit_ref }}", publish)
            self.assertIn("cargo install --locked --path", publish)
            self.assertNotIn("c47f05efb2aa2f3f8e6028400a51a060d24e16a6", publish)
        # The NSH app reads forms/: a change there runs its type check and tests (scripts/ci_plan.py decides for
        # both ci.yml and nsh.yml).
        plan = (REPOSITORY_ROOT / "scripts/ci_plan.py").read_text()
        self.assertIn("^(nsh/|forms/|", plan)

    @unittest.skipIf(sys.platform == "win32", "release preflight runs on Ubuntu")
    def test_nsh_version_preflight_accepts_dispatch_and_rejects_bad_tags(self) -> None:
        step = self.job("preflight").split("        run: |\n", 1)[1].split("\n      - name:", 1)[0]
        script = "\n".join(line[10:] for line in step.splitlines())
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "nsh").mkdir()
            config = root / "nsh/nsh.json"
            config.write_text(json.dumps({"version": "0.2.0"}))
            git = root / "git"
            git.write_text('#!/bin/sh\ncase "$1" in\nrev-parse) echo abc;;\ntag) echo "$GITHUB_REF_NAME";;\nesac\n')
            git.chmod(0o755)
            env = dict(os.environ, PATH=f"{root}{os.pathsep}{os.environ['PATH']}",
                       GITHUB_EVENT_NAME="push", GITHUB_REF_TYPE="tag", GITHUB_SHA="abc",
                       GITHUB_OUTPUT=str(root / "output"))
            def check(tag, event="push"):
                return subprocess.run(["bash", "-e", "-o", "pipefail", "-c", script],
                                      cwd=root, env=dict(env, GITHUB_REF_NAME=tag, GITHUB_EVENT_NAME=event),
                                      capture_output=True, text=True)
            self.assertEqual(check("v0.2.0").returncode, 0)
            self.assertEqual(check("feat/nsh-release-g", "workflow_dispatch").returncode, 0)
            self.assertIn("does not match nsh/nsh.json", check("v0.1.0").stderr)
            self.assertIn("exact vMAJOR.MINOR.PATCH", check("v0.2.0-test").stderr)
            config.write_text(json.dumps({"version": ""}))
            self.assertNotEqual(check("v0.2.0").returncode, 0)
            config.write_text("not json")
            self.assertNotEqual(check("v0.2.0").returncode, 0)

    def test_every_publishable_build_depends_on_exact_tag_preflight(self) -> None:
        self.assert_preflight_gates(self.workflow)
        preflight = self.job("preflight")
        self.assertIn('"nsh/nsh.json"', preflight)
        self.assertIn('"$TAG_VERSION" != "$NSH_VERSION"', preflight)
        for job_name in ("build-windows", "build-linux"):
            self.assertIn("needs: preflight", self.job(job_name))
        self.assertIn("needs: preflight", self.job("build-windows-store"))
        self.assertIn(
            "needs: [preflight, build-windows, build-windows-store, build-linux]",
            self.job("release"),
        )
        self.assertNotIn("build-macos:", self.workflow)
        self.assertNotIn("*.dmg", self.workflow)

    def test_macos_workflow_preflight_and_publish_shape(self) -> None:
        self.assert_preflight_gates(self.macos_workflow)
        # A pull request never starts a GitHub macOS job by itself (docs/CI.md).
        self.assertNotIn("pull_request", self.macos_workflow)
        self.assertNotIn("pull_request", self.linux_release_workflow)
        self.assertIn("scripts/package_macos_release.sh", self.macos_workflow)
        preflight = self.job("preflight", self.macos_workflow)
        self.assertIn("NSH_VERSION=", preflight)
        self.assertIn('json.load(open(sys.argv[1], encoding="utf-8"))', preflight)
        self.assertNotIn('NSH_VERSION="$(awk', preflight)
        self.assertIn('"$TAG_VERSION" != "$NSH_VERSION"', preflight)
        self.assertIn("nsh/nsh.json version $NSH_VERSION", preflight)
        self.assertIn("Cargo.lock package-lock.json nsh/Cargo.lock", preflight)
        self.assertEqual(self.justfile.count("scripts/set_release_version.py"), 2)
        build_macos = self.job("build-macos", self.macos_workflow)
        self.assertIn("needs: preflight", build_macos)
        # Tag and manual runs only, so the old fork-pull-request skip is gone with the trigger.
        self.assertNotIn("\n    if:", build_macos.split("    steps:", 1)[0])
        publish = self.job("publish", self.macos_workflow)
        self.assertIn("needs: [preflight, build-macos]", publish)
        self.assertIn("github.event_name == 'push'", publish)
        self.assertIn("contents: write", publish)
        without_publish = self.macos_workflow.replace(publish, "")
        self.assertNotIn("contents: write", without_publish)
        self.assertIn("contents: read", self.macos_workflow)

    def test_macos_public_artifact_is_signed_notarized_and_verified(self) -> None:
        macos = self.job("build-macos", self.macos_workflow)
        script = self.macos_package_script
        for secret in (
            "APPLE_CERTIFICATE_P12",
            "APPLE_CERTIFICATE_PASSWORD",
            "APPLE_API_KEY_P8",
            "APPLE_API_KEY_ID",
            "APPLE_API_ISSUER_ID",
        ):
            self.assertIn(f"secrets.{secret}", macos)
        self.assertNotIn("if: env.APPLE_", macos)
        self.assertIn("REQUIRE_NOTARIZATION=1", self.macos_workflow)
        self.assertIn("security set-key-partition-list", macos)
        self.assertIn("security find-identity -v -p codesigning", macos)
        self.assertIn('--keychain "$KEYCHAIN_PATH"', script)
        self.assertNotIn(
            'SIGNING_IDENTITY="Developer ID Application:',
            macos + script,
        )
        self.assertIn("Goldcoders Corp (5KZ8MD34QW)", macos)
        self.assertIn("codesign --force --options runtime", script)
        self.assertIn(
            "--entitlements assets/macos/entitlements.mac.plist", script
        )
        self.assertIn("xcrun notarytool submit", script)
        self.assertIn("--output-format json", script)
        self.assertIn('result.get("status") == "Accepted"', script)
        self.assertIn('xcrun stapler staple "$APP"', script)
        self.assertIn('xcrun stapler staple "$DMG"', script)
        self.assertIn('xcrun stapler validate "$DMG"', script)
        self.assertIn('spctl --assess --type execute --verbose=2 "$APP"', script)
        self.assertIn("nsh package --target macos --arch universal", script)
        self.assertIn('Set :CFBundleExecutable eBIRForms', script)
        self.assertIn('ARCHIVE_BASE="eBIRForms-$VERSION"', script)
        self.assertIn('"$APP/Contents/Resources/AppIcon.icns"', script)
        self.assertIn(
            "codesign --verify --deep --strict --verbose=2 \"$APP\"", script
        )
        # Update archives are made again from the signed, stapled app.
        self.assertLess(
            script.index('xcrun stapler staple "$APP"'),
            script.index('tar -czf "$OUT_DIR/$archive"'),
        )
        self.assertNotIn("crates/bir-shell", macos + script)
        self.assertIn("buwiz-forms/target/release-artifacts/*.tar.gz", macos)
        self.assertIn('hdiutil attach "$DMG" -nobrowse -readonly', script)
        self.assertIn(
            'python3 scripts/audit_no_legacy.py --package-root "$MOUNTED_APP"',
            script,
        )
        self.assertIn("if-no-files-found: error", macos)
        self.assertNotIn("*.zip", macos)

    def test_package_script_refuses_adhoc_when_notarization_is_required(
        self,
    ) -> None:
        if sys.platform == "win32":
            self.skipTest("bash on Windows may resolve to WSL's System32 bash")
        bash = shutil.which("bash")
        if bash is None:
            self.skipTest("bash is required to exercise package_macos_release.sh")
        with tempfile.TemporaryDirectory() as tmp:
            out_dir = Path(tmp) / "release-artifacts"
            env = dict(os.environ)
            env.update(
                {
                    "VERSION": "1.2.3",
                    "REQUIRE_NOTARIZATION": "1",
                    "SIGNING_IDENTITY": "-",
                    "OUT_DIR": str(out_dir),
                }
            )
            for name in (
                "NOTARY_KEY_PATH",
                "NOTARY_KEY_ID",
                "NOTARY_ISSUER_ID",
            ):
                env.pop(name, None)
            result = subprocess.run(
                [bash, str(MACOS_PACKAGE_SCRIPT_PATH)],
                env=env,
                cwd=REPOSITORY_ROOT,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("REQUIRE_NOTARIZATION", result.stderr)
            self.assertFalse(
                out_dir.exists(),
                "script must fail before creating any output",
            )

    def test_windows_artifacts_are_audited_and_signed_when_configured(self) -> None:
        windows = self.windows_job("installers")
        script = self.nsh_windows_package
        for secret in ("WINDOWS_CERTIFICATE_PFX", "WINDOWS_CERTIFICATE_PASSWORD"):
            self.assertIn(f"inputs.release && !inputs.store && secrets.{secret}", windows)
        self.assertIn("$hasPfx -xor $hasPassword", script)
        self.assertIn("::warning title=Unsigned Windows artifacts::", script)
        self.assertIn("sign /fd SHA256 /td SHA256", script)
        self.assertIn("verify /pa /all /v", script)
        self.assertLess(script.index("Sign-WindowsArtifact $exe"), script.index("& $iscc /Q"))
        self.assertLess(script.index("audit_installer_sources.py"), script.index("& $iscc /Q"))
        self.assertIn("audit_final_setup.ps1') -Installer $setup -Nsh", script)
        self.assertIn("Start-Process msiexec.exe", script)
        self.assertIn("makeappx.exe') unpack", script)
        self.assertIn("audit_no_legacy.py", script)
        self.assertNotIn("7z", script)
        self.assertLess(script.index("CreateFromDirectory"), script.index("New-Item -ItemType File -Path (Join-Path $stage $marker)"))

        self.assertIn("if-no-files-found: error", windows)
        upload = windows.split("- name: Upload Windows Artifact", maxsplit=1)[1]
        for artifact in ("*-Setup.exe", "*.msi", "*.msix", "*-windows-x86_64.zip", "SHA256SUMS-windows-x64.txt"):
            self.assertIn(f"target/release-artifacts/{artifact}", upload)

        public_windows_job = self.job("build-windows")
        self.assertIn("uses: ./.github/workflows/release-windows.yml", public_windows_job)
        self.assertIn("release: ${{ github.event_name == 'push' }}", public_windows_job)
        self.assertIn("secrets: inherit", public_windows_job)
        self.assertIn("needs: preflight", public_windows_job)

        public_release = self.job("release")
        for artifact in ("*-Setup.exe", "*.msi", "*-windows-x86_64.zip", "SHA256SUMS-windows-x64.txt"):
            self.assertIn(f"artifacts/**/{artifact}", public_release)
        # The Store's .msix is unsigned and cannot be sideloaded: never on the public release, nor its sums
        # (windows_candidate_certification.py: public_release_allows_msix is False).
        files = public_release.split("files: |", maxsplit=1)[1].split("\n\n", maxsplit=1)[0]
        self.assertNotIn(".msix", files)
        self.assertNotIn("SHA256SUMS-windows-*", files)
        self.assertNotIn("windows-store", files)

    def test_every_platform_audits_its_packages_against_store_gmail(self) -> None:
        # Every platform's packages are audited against STORE_GMAIL after the detector's positive control. That no
        # build gets the client without the switch is test_store_gmail.py's
        # test_no_release_build_gets_the_google_client_without_the_switch, the one place that rule is stated.
        for name, text, step in (
            ("release-linux.yml", self.linux_release_workflow, "- name: Check the Linux packages against STORE_GMAIL"),
            ("release-macos.yml", self.macos_workflow, "- name: Check the macOS archives against STORE_GMAIL"),
        ):
            with self.subTest(workflow=name):
                check = text.split(step, maxsplit=1)[1].split("- name:", maxsplit=1)[0]
                self.assertIn("expect=--absent", check)
                self.assertIn("expect=--present", check)
                self.assertIn('audit_google_client.py "$expect"', check)
                self.assertLess(check.index("audit_google_client.py --self-test"), check.index('audit_google_client.py "$expect"'))
        linux = self.linux_release_workflow
        self.assertLess(
            linux.index("- name: Build Linux packages"), linux.index("- name: Check the Linux packages against STORE_GMAIL")
        )
        macos = self.macos_workflow
        self.assertLess(
            macos.index("REQUIRE_NOTARIZATION=1 bash scripts/package_macos_release.sh"),
            macos.index("- name: Check the macOS archives against STORE_GMAIL"),
        )

    def test_linux_arm64_runner_build_uses_parallel_thin_lto(self) -> None:
        script = self.linux_build_script
        self.assertIn('if [ "$ARCH" = arm64 ]; then', script)
        self.assertIn('CARGO_PROFILE_RUNNER_LTO:-thin', script)
        self.assertIn('CARGO_PROFILE_RUNNER_CODEGEN_UNITS:-4', script)
        self.assertLess(
            script.index('CARGO_PROFILE_RUNNER_LTO'),
            script.index('nsh package --target linux'),
        )

    def test_the_store_msix_gets_the_google_client_only_with_store_gmail(self) -> None:
        store = self.job("build-windows-store")
        self.assertIn("uses: ./.github/workflows/release-windows.yml", store)
        self.assertIn("store: true", store)
        self.assertIn("release: ${{ github.event_name == 'push' }}", store)
        # Named secrets, never inherit: no signing certificate, and the client only behind the variable.
        self.assertNotIn("secrets: inherit", store)
        self.assertNotIn("WINDOWS_CERTIFICATE", store)
        # The direct downloads take their secrets whole; their build gates the client on the same switch.
        self.assertIn("secrets: inherit", self.job("build-windows"))
        self.assertNotIn("store:", self.job("build-windows"))

        windows = self.windows_job("installers")
        for secret in ("WINDOWS_CERTIFICATE_PFX", "WINDOWS_CERTIFICATE_PASSWORD"):
            self.assertIn(f"inputs.release && !inputs.store && secrets.{secret}", windows)
        self.assertIn("-MsixOnly:$${{ inputs.store }} -NoMsix:$${{ inputs.release && !inputs.store }}", windows)

        check = windows.split("- name: Check the Store package against STORE_GMAIL", maxsplit=1)[1]
        check = check.split("- name:", maxsplit=1)[0]
        self.assertIn("if: ${{ inputs.store }}", check)
        # The same condition that gave the build the client decides which way the package is checked.
        self.assertIn("GMAIL_BUILT_IN: ${{ inputs.release && vars.STORE_GMAIL == '1' }}", check)
        self.assertIn("$expect = '--absent'", check)
        self.assertIn("$expect = '--present'", check)
        self.assertLess(check.index("audit_google_client.py --self-test"), check.index("audit_google_client.py $expect"))
        self.assertLess(
            windows.index("- name: Package and audit the NSH Windows installers"),
            windows.index("- name: Check the Store package against STORE_GMAIL"),
        )
        store_upload = windows.split("- name: Upload the Store package", maxsplit=1)[1]
        self.assertIn("if: ${{ inputs.store }}", store_upload)
        self.assertIn("name: windows-store", store_upload)
        self.assertIn("SHA256SUMS-windows-store-x64.txt", store_upload)
        self.assertIn("SHA256SUMS-windows-store-x64.txt", self.nsh_windows_package)
        control = windows.split("- name: Check the direct downloads against STORE_GMAIL", maxsplit=1)[1]
        control = control.split("- name:", maxsplit=1)[0]
        self.assertIn("if: ${{ inputs.release && !inputs.store }}", control)
        self.assertIn("GMAIL_BUILT_IN: ${{ inputs.release && vars.STORE_GMAIL == '1' }}", control)
        self.assertIn("$expect = '--absent'", control)
        self.assertIn("$expect = '--present'", control)
        self.assertLess(control.index("audit_google_client.py --self-test"), control.index("audit_google_client.py $expect"))
        self.assertIn("*-windows-x86_64.zip", control)
        has_client = "HAS_CLIENT: ${{ secrets.GOOGLE_CLIENT_ID != '' && secrets.GOOGLE_CLIENT_SECRET != '' }}"
        for step in (control, check):
            # Each audit's exit code stops the step where it runs; empty secrets are named, not a bare "not found".
            audits = step.count("python scripts/audit_google_client.py")
            self.assertEqual(step.count("if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }"), audits)
            self.assertIn(has_client, step)
            self.assertIn("::error title=Google OAuth client secrets are empty::", step)

    def test_no_windows_file_is_uploaded_before_it_was_installed_and_started(self) -> None:
        windows = self.windows_job("installers")
        name = "- name: Install and start the finished files"
        step = windows.split(name, maxsplit=1)[1].split("\n      - ", maxsplit=1)[0]
        # In every run, a release's too: no condition, and no way to go on after a failure.
        self.assertNotIn("if:", step)
        self.assertNotIn("continue-on-error", step)
        self.assertIn("'.exe', '.msi', '.zip', '.msix'", step)
        self.assertIn("./scripts/smoke_windows_release.ps1 -Files $files.FullName -RequireActivation", step)
        self.assertLess(windows.index("- name: Package and audit the NSH Windows installers"), windows.index(name))
        for upload in ("- name: Upload Windows Artifact", "- name: Upload the Store package"):
            self.assertLess(windows.index(name), windows.index(upload))
        self.assertIn("needs: [preflight, build-windows, build-windows-store, build-linux]", self.job("release"))

    def test_msix_packaging_and_smoke_scripts_enforce_runtime_and_registration_policies(
        self,
    ) -> None:
        self.assertIn("dumpbin", self.package_msix)
        self.assertIn("/dependents", self.package_msix)
        self.assertIn("Get-AppxPackage -Name $identityName", self.smoke_msix)
        self.assertIn("Refusing to smoke-test because", self.smoke_msix)
        self.assertIn("EnableLUA", self.smoke_msix)
        self.assertIn(
            "& $makeAppx unpack /p $packagePath /d $layoutPath /o",
            self.smoke_msix,
        )
        self.assertIn("RequireActivation", self.smoke_msix)
        self.assertIn("ebirforms-no-self-update", self.package_msix)

    def test_final_setup_audit_checks_registration_name_and_after_uninstall(
        self,
    ) -> None:
        self.assertIn("$name -ieq 'dev.goldcoders.bir_is1'", self.final_setup_audit)
        self.assertIn("$name -ieq 'Buwiz Forms_is1'", self.final_setup_audit)
        self.assertIn("$name -ieq 'eBIRForms_is1'", self.final_setup_audit)
        self.assertIn("$name -ieq $Msi101ProductKey", self.final_setup_audit)
        self.assertIn("{7D34EC81-B0C0-4538-A824-3DB2B9EA2937}", self.final_setup_audit)
        self.assertIn("$displayName -ilike 'Buwiz Forms*'", self.final_setup_audit)
        self.assertIn("$displayName -ilike 'eBIRForms*'", self.final_setup_audit)
        self.assertIn(
            "$remaining = Find-EbirFormsUninstallEntry",
            self.final_setup_audit,
        )
        self.assertIn("if ($remaining)", self.final_setup_audit)
        uninstall = self.final_setup_audit.index(
            "Start-Process -FilePath $uninstaller"
        )
        registration_check = self.final_setup_audit.index(
            "$remaining = Find-EbirFormsUninstallEntry"
        )
        self.assertLess(uninstall, registration_check)

    def test_ci_tests_python_policy_and_audits_a_real_unsigned_setup(self) -> None:
        self.assertIn(
            "python -m unittest discover -s scripts/tests -v",
            self.ci_workflow,
        )
        check = self.job("check", self.ci_workflow)
        # `changes` picks the systems (scripts/ci_plan.py); the test lane can run all three.
        plan = (REPOSITORY_ROOT / "scripts/ci_plan.py").read_text()
        self.assertIn('"macos": {"os": "macos-15", "target": "aarch64-apple-darwin"}', plan)
        self.assertIn('"linux": {"os": "ubuntu-22.04", "target": "x86_64-unknown-linux-gnu"}', plan)
        self.assertIn('"windows": {"os": "windows-latest", "target": "x86_64-pc-windows-msvc"}', plan)
        self.assertEqual(
            check.count('install_pinned_prebuilt_tool just "$(prebuilt_pin JUST_VERSION)"'),
            1,
        )
        self.assertEqual(check.count("Install-PinnedPrebuiltTool 'just' $version"), 1)
        self.assertEqual(check.count("run: just --summary"), 1)
        just_install = re.search(
            r"(?ms)^    - name: Install just\n(.*?)(?=^    - |\Z)",
            check,
        )
        just_step = re.search(
            r"(?ms)^    - name: Validate justfile\n(.*?)(?=^    - |\Z)",
            check,
        )
        self.assertIsNotNone(just_install)
        self.assertIsNotNone(just_step)
        self.assertLess(
            check.index("    - name: Install Rust Toolchain"),
            check.index("    - name: Rust Cache"),
        )
        self.assertLess(
            check.index("    - name: Rust Cache"),
            check.index("    - name: Install just"),
        )
        self.assertLess(
            check.index("run: just --summary"),
            check.index("    - name: Test\n"),
        )
        for match in re.finditer(
            r"(?m)^\s*(?:run:\s*)?cargo (?:check|test)\b",
            check,
        ):
            self.assertGreater(match.start(), check.index("run: just --summary"))
        self.assertNotIn("choco install just -y", check)
        setup = self.job("windows-setup", self.ci_workflow)
        self.assertIn("uses: ./.github/workflows/release-windows.yml", setup)
        self.assertNotIn("secrets: inherit", setup)
        self.assertIn("needs.changes.outputs.installer", setup)
        self.assertNotIn("check_pe_stack_reserve.py", check)

    def test_workflows_never_compile_just_or_gpui_agent_cli(self) -> None:
        compiled = []
        for path in sorted((REPOSITORY_ROOT / ".github/workflows").glob("*.yml")):
            for line_number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                if re.search(r"\bcargo\s+install\b", line) and re.search(
                    r"\b(?:just|gpui-agent-cli)\b", line
                ):
                    compiled.append(f"{path.name}:{line_number}: {line.strip()}")
        self.assertEqual(compiled, [])

        nsh = (REPOSITORY_ROOT / ".github/workflows/nsh.yml").read_text(encoding="utf-8")
        self.assertIn(
            'install_pinned_prebuilt_tool gpui-agent-cli "$(prebuilt_pin GPUI_AGENT_CLI_VERSION)"',
            nsh,
        )
        self.assertIn(
            'install_pinned_prebuilt_tool just "$(prebuilt_pin JUST_VERSION)"',
            nsh,
        )

    def test_no_store_build_passes_a_dev_or_agent_feature(self) -> None:
        # #556 box 3 (a)+(b): nothing in a store/release build path may compile in a `dev` or `agent`
        # feature. `mas_build` is the one feature a store build legitimately passes. The scan covers
        # every release workflow and every packaging script: a future edit that adds `--features dev`
        # or `--features agent` to any of them fails here first.
        scanned = {
            "release.yml": self.workflow,
            "release-linux.yml": self.linux_release_workflow,
            "release-windows.yml": self.windows_workflow,
            "release-macos.yml": self.macos_workflow,
            "package_macos_release.sh": self.macos_package_script,
            "build-packages.sh": self.linux_build_script,
            "package_msix.ps1": self.package_msix,
            "package_nsh_windows.ps1": self.nsh_windows_package,
        }
        for name, text in scanned.items():
            for line in text.splitlines():
                if "--features" not in line:
                    continue
                features = line.split("--features", maxsplit=1)[1]
                with self.subTest(file=name, line=line.strip()):
                    self.assertNotRegex(features, r"(^|[\s,\"'])dev([\s,\"']|$)")
                    self.assertNotRegex(features, r"(^|[\s,\"'])agent([\s,\"']|$)")

    def test_packaging_never_reads_the_development_environment(self) -> None:
        # #556 box 3 (b)+(c): the scripts that build the artifacts a store ships never read the
        # development environment. A compile-time bake is the real vector (nsh/src/dev_env.rs reads
        # BUWIZ_ANDROID_DEV* with option_env!): a packaging script that exported or consumed any of
        # these would put development settings into the artifact. The job-level copies in
        # release-windows.yml/release-linux.yml feed that job's test steps only; release binaries
        # ignore BIR_AUTH_BYPASS and the file-panel seam is compiled out of them.
        scanned = {
            "package_macos_release.sh": self.macos_package_script,
            "build-packages.sh": self.linux_build_script,
            "package_msix.ps1": self.package_msix,
            "package_nsh_windows.ps1": self.nsh_windows_package,
        }
        # smoke_msix.ps1 is deliberately not scanned: it RUNS the finished artifact, and a run of it
        # with the dry-run sender is this repository's safety rule, not a development setting in the build.
        for name, text in scanned.items():
            with self.subTest(file=name):
                for dev_setting in (
                    "BIR_AUTH_BYPASS",
                    "BIR_SFTP_DRY_RUN",
                    "BUWIZ_ANDROID_DEV",
                    "GPUI_AGENT",
                    "gpui-agent-cli",
                ):
                    self.assertNotIn(dev_setting, text)

    def test_the_agent_feature_stays_out_of_the_default_build(self) -> None:
        # #556 box 3 (b): gpui-agent reaches a binary only through the opt-in `agent` cargo feature.
        # The default feature set must stay empty so `nsh package` — which never names features —
        # can never link the control plane into a store build.
        features = re.split(r"(?m)^\[", self.nsh_cargo.split("[features]", maxsplit=1)[1], maxsplit=1)[0]
        default = next(line for line in features.splitlines() if line.startswith("default"))
        self.assertEqual(default.strip(), 'default = []')
        agent = next(line for line in features.splitlines() if line.startswith("agent"))
        self.assertIn("dep:gpui-agent", agent)

    def test_the_justfile_store_recipes_carry_no_development_settings(self) -> None:
        # #556 box 3 for the owner-run store builds: the justfile's store and upload recipes
        # (there is no iOS or Google Play workflow; these recipes ARE those builds) never touch the
        # development environment and never pass a dev/agent feature. The one designed exception is
        # the MAS recipe's NSH_MAS_AGENT mechanism for internal TestFlight, defaulting off and refused
        # at upload without the explicit testflight-agent path — covered by test_agent_upload_guard.py.
        def recipe(name):
            # A justfile recipe's body: from its header line to the next line that starts a new
            # recipe, an attribute line or the file's end (a non-indented, non-empty line).
            lines = self.justfile.splitlines(keepends=True)
            start = next(
                k for k, line in enumerate(lines)
                if re.match(rf"^{re.escape(name)}(?:\s[^:\n]*)?:(\s.*)?$", line)
            )
            end = len(lines)
            for k in range(start + 1, len(lines)):
                line = lines[k]
                if line.strip() and not line[0].isspace() and not line.startswith("#"):
                    end = k
                    break
            return "".join(lines[start:end])

        recipes = {}
        for name in (
            "app",
            "_package-mac-appstore",
            "testflight-upload",
            "ios-appstore",
            "ios-appstore-upload",
            "ios-appstore-version",
            "_ios-publish",
            "play-bundle",
            "play-sign",
        ):
            recipes[name] = recipe(name)
        for name, body in recipes.items():
            with self.subTest(recipe=name):
                self.assertTrue(body, f"recipe {name} not found")
                self.assertNotIn("BIR_AUTH_BYPASS", body)
                self.assertNotIn("BIR_SFTP_DRY_RUN", body)
                for line in body.splitlines():
                    if "--features" in line:
                        features = line.split("--features", maxsplit=1)[1]
                        self.assertNotRegex(features, r"(^|[\s,\"'])dev([\s,\"']|$)")
                        self.assertNotRegex(features, r"(^|[\s,\"'])agent([\s,\"']|$)")

    def test_the_mas_agent_mechanism_defaults_off_and_is_upload_guarded(self) -> None:
        # The one intentional agent path of any store build: internal TestFlight only. The recipe
        # must default the switch off, and both upload recipes must run the guard that refuses an
        # agent build without the explicit testflight-agent allowance.
        match = re.search(r"(?ms)^_package-mac-appstore\s.*?(?=^[a-z_\[]|\Z)", self.justfile)
        body = match.group(0) if match else ""
        self.assertIn("export NSH_MAS_AGENT=0", body)
        for upload in ("testflight-upload", "_ios-publish"):
            match = re.search(rf"(?ms)^{upload}.*?(?=^[a-z_\[]|\Z)", self.justfile)
            body = match.group(0) if match else ""
            with self.subTest(recipe=upload):
                self.assertIn("agent_upload_guard.py check", body)

    def test_setup_scripts_keep_the_gpui_agent_version_pinned(self) -> None:
        self.assertIn('prebuilt_pin GPUI_AGENT_CLI_VERSION', self.linux_setup)
        self.assertIn(
            "GPUI_AGENT_CLI_VERSION not found",
            self.linux_setup,
        )
        self.assertIn('prebuilt_report_pinned gpui-agent gpui-agent-cli gpui-agent', self.linux_setup)
        self.assertIn(
            'install_pinned_tool gpui-agent-cli "$version"', self.linux_setup
        )
        self.assertNotIn("gpui-agent?rev=", self.linux_setup)
        self.assertIn(
            "cargo build --locked -p bir-cli",
            self.linux_setup,
        )
        self.assertNotIn("--locked gpui-agent-cli", self.linux_setup)
        self.assertNotIn("installing from main", self.linux_setup)
        self.assertIn("Read-PrebuiltPin 'GPUI_AGENT_CLI_VERSION'", self.windows_setup)
        self.assertRegex(
            self.windows_setup,
            r"Install-PinnedTool\s+'gpui-agent-cli'\s+\$gpuiVersion",
        )
        self.assertIn("3010", self.windows_setup)



if __name__ == "__main__":
    unittest.main()
