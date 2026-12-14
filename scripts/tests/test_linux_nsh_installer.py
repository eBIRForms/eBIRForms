from __future__ import annotations

import hashlib
import io
import os
import platform
import subprocess
import tarfile
import tempfile
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
INSTALLER = ROOT / "packaging/linux/install-linux.sh"


@unittest.skipUnless(platform.system() == "Linux", "uses Linux installer utilities")
class LinuxNshInstallerTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.home = Path(self.temp.name) / "home"
        self.home.mkdir()
        self.downloads = Path(self.temp.name) / "downloads"
        self.downloads.mkdir()
        self.arch = "x64" if platform.machine() == "x86_64" else "arm64"
        self.archive = self.write_archive("0.2.0", "Buwiz Forms", "BuwizForms", compatibility=True)

    def write_archive(self, version: str, root: str, executable: str, compatibility: bool = False) -> Path:
        archive = self.downloads / f"eBIRForms-Linux-{self.arch}-{version}.tar.gz"
        with tarfile.open(archive, "w:gz") as output:
            for name, data, mode in (
                (executable, b"#!/bin/sh\nexit 0\n", 0o755),
                ("nsh/app.json", b"{}", 0o644),
                ("dev.goldcoders.bir.desktop", b"[Desktop Entry]\nExec=eBIRForms\n", 0o644),
                ("dev.goldcoders.bir.png", b"fixture", 0o644),
            ):
                info = tarfile.TarInfo(f"{root}/{name}")
                info.size = len(data)
                info.mode = mode
                output.addfile(info, io.BytesIO(data))
            if compatibility:
                link = tarfile.TarInfo(f"{root}/eBIRForms")
                link.type = tarfile.SYMTYPE
                link.linkname = executable
                link.mode = 0o777
                output.addfile(link)
        checksum = hashlib.sha256(archive.read_bytes()).hexdigest()
        sums = self.downloads / f"SHA256SUMS-linux-{self.arch}.txt"
        with sums.open("a") as output:
            output.write(f"{checksum}  {archive.name}\n")
        return archive

    def run_installer(self, *args: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            ["sh", str(INSTALLER), *args],
            env={**os.environ, "HOME": str(self.home)},
            text=True, capture_output=True, check=False,
        )

    def install(self, version: str = "0.2.0") -> subprocess.CompletedProcess[str]:
        return self.run_installer(
            "--tarball", "--from-dir", str(self.downloads), "--version", version
        )

    def test_tarball_install_and_uninstall_preserves_nsh_layout(self) -> None:
        result = self.install()
        self.assertEqual(result.returncode, 0, result.stderr)
        app = self.home / ".local/share/ebirforms"
        self.assertEqual((self.home / ".local/bin/ebirforms").resolve(), app / "BuwizForms")
        self.assertEqual((app / "eBIRForms").resolve(), app / "BuwizForms")
        self.assertTrue((app / "eBIRForms").is_symlink())
        self.assertTrue((app / "nsh/app.json").is_file())
        self.assertFalse((app / "ebirforms-no-self-update").exists())
        desktop = self.home / ".local/share/applications/dev.goldcoders.bir.desktop"
        self.assertIn(f'Exec="{app}/BuwizForms"', desktop.read_text())
        result = self.run_installer("--uninstall", "--tarball")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse(app.exists())
        self.assertFalse(desktop.exists())
        self.assertFalse((self.home / ".local/bin/ebirforms").is_symlink())

    def test_release_tarball_carries_the_curated_desktop_metadata(self) -> None:
        build = (ROOT / "packaging/linux/build-packages.sh").read_text()
        curated = (ROOT / "assets/linux/dev.goldcoders.bir.desktop").read_text()
        replacement = 'install -m644 "$ROOT/assets/linux/dev.goldcoders.bir.desktop" "$payload/dev.goldcoders.bir.desktop"'
        archive = 'tar -czf "$OUT/$base.tar.gz"'
        self.assertIn("Name=Buwiz Forms", curated)
        self.assertIn("Comment=Prepare, validate and file Philippine BIR tax returns", curated)
        self.assertIn("Categories=Office;Finance;", curated)
        self.assertIn(replacement, build)
        self.assertIn('payload="$stage/$name"', build)
        self.assertIn('ln -s "$executable" "$payload/eBIRForms"', build)
        self.assertNotIn('mv "$payload/$executable" "$payload/eBIRForms"', build)
        self.assertIn('updater="$artifact_stem-$app_version-linux-$RPM_ARCH.tar.gz"', build)
        self.assertIn('ln -s "/usr/lib/ebirforms/$executable" "$system/usr/bin/ebirforms"', build)
        self.assertLess(build.index(replacement), build.index(archive))

    def test_arch_package_version_preserves_the_release_version(self) -> None:
        build = (ROOT / "packaging/linux/build-packages.sh").read_text()
        conversion = "sed 's/[+~-]/./g'"
        self.assertNotIn("tr '+-~' '...'", build)
        self.assertEqual(build.count(conversion), 2)
        converted = subprocess.run(
            ["bash", "-c", "printf '%s' '0.2.1-pr+one~two' | " + conversion],
            text=True, capture_output=True, check=True,
        ).stdout
        self.assertEqual(converted, "0.2.1.pr.one.two")

    def test_an_old_release_tarball_uses_its_own_executable(self) -> None:
        self.write_archive("1.0.1", "eBIRForms", "eBIRForms")
        result = self.install("1.0.1")
        self.assertEqual(result.returncode, 0, result.stderr)
        app = self.home / ".local/share/ebirforms"
        self.assertEqual((self.home / ".local/bin/ebirforms").resolve(), app / "eBIRForms")
        self.assertFalse((app / "BuwizForms").exists())
        desktop = self.home / ".local/share/applications/dev.goldcoders.bir.desktop"
        self.assertIn(f'Exec="{app}/eBIRForms"', desktop.read_text())

    def test_replacing_an_install_removes_the_prior_layout(self) -> None:
        self.assertEqual(self.install().returncode, 0)
        self.write_archive("1.0.1", "eBIRForms", "eBIRForms")
        result = self.install("1.0.1")
        self.assertEqual(result.returncode, 0, result.stderr)
        app = self.home / ".local/share/ebirforms"
        self.assertFalse((app / "BuwizForms").exists())
        self.assertEqual((self.home / ".local/bin/ebirforms").resolve(), app / "eBIRForms")

    def test_empty_download_directory_is_rejected(self) -> None:
        for path in self.downloads.iterdir():
            path.unlink()
        result = self.install()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Missing checksum file", result.stderr)

    def test_corrupt_archive_is_rejected_before_install(self) -> None:
        self.archive.write_bytes(b"corrupt")
        result = self.install()
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse((self.home / ".local/bin/ebirforms").exists())

    def test_invalid_version_is_rejected(self) -> None:
        result = self.run_installer("--version", "../bad", "--tarball")
        self.assertEqual(result.returncode, 2)
        self.assertIn("Invalid release version", result.stderr)
