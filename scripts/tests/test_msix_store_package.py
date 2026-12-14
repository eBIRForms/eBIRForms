"""Static checks for the Microsoft Store MSIX package inputs.

These checks prove the repository-side Store requirements before a tag build exists: identity, exact capabilities,
the version mapping, icon payloads, resources.pri generation, Store update markers, and the release job's audit shape.
They do not replace the post-build package inspection or the Windows App Certification Kit.
"""

import re
import struct
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
NS = {
    "m": "http://schemas.microsoft.com/appx/manifest/foundation/windows10",
    "uap": "http://schemas.microsoft.com/appx/manifest/uap/windows10",
}
SCALES = {
    "100": 1.0,
    "125": 1.25,
    "150": 1.5,
    "200": 2.0,
    "400": 4.0,
}


def png_size(path: Path) -> tuple[int, int]:
    header = path.read_bytes()[:24]
    if len(header) < 24 or header[:8] != b"\x89PNG\r\n\x1a\n":
        raise AssertionError(f"{path}: not a PNG")
    return struct.unpack(">II", header[16:24])


class MsixStorePackageTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.manifest = ET.parse(ROOT / "assets/windows/AppxManifest.xml")
        cls.root = cls.manifest.getroot()
        cls.package_msix = (ROOT / "scripts/package_msix.ps1").read_text(encoding="utf-8")
        cls.package_windows = (ROOT / "scripts/package_nsh_windows.ps1").read_text(encoding="utf-8")
        cls.release_windows = (ROOT / ".github/workflows/release-windows.yml").read_text(encoding="utf-8")
        cls.release = (ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")

    def test_identity_version_shape_and_capabilities_are_the_store_ones(self):
        identity = self.root.find("m:Identity", NS)
        self.assertIsNotNone(identity)
        self.assertEqual(identity.attrib["Name"], "GOLDCODERSCORP.ebirforms")
        self.assertRegex(identity.attrib["Publisher"], r"^CN=[0-9A-Fa-f-]{36}$")
        self.assertEqual(identity.attrib["Version"], "MSIX_VERSION_PLACEHOLDER")
        self.assertEqual(identity.attrib["ProcessorArchitecture"], "x64")

        properties = self.root.find("m:Properties", NS)
        self.assertIsNotNone(properties)
        self.assertEqual(properties.findtext("m:DisplayName", default="", namespaces=NS), "Buwiz Forms")
        self.assertEqual(properties.findtext("m:PublisherDisplayName", default="", namespaces=NS), "GoldCoders Corp")
        application = self.root.find("m:Applications/m:Application", NS)
        self.assertIsNotNone(application)
        self.assertEqual(application.attrib["Id"], "eBIRForms")
        visual = application.find("uap:VisualElements", NS)
        self.assertIsNotNone(visual)
        self.assertEqual(visual.attrib["DisplayName"], "Buwiz Forms")

        capabilities = self.root.find("m:Capabilities", NS)
        self.assertIsNotNone(capabilities)
        self.assertEqual([node.attrib.get("Name") for node in capabilities], ["internetClient", "runFullTrust"])
        self.assertNotIn("internetClientServer", [node.attrib.get("Name") for node in capabilities])
        self.assertNotIn("privateNetworkClientServer", [node.attrib.get("Name") for node in capabilities])

        self.assertIn('BuildNumber = [int]$patch', self.package_windows)
        self.assertIn('$msixVersion = "$($matches[1]).$($matches[2]).$BuildNumber.0"', self.package_msix)

    def test_every_manifest_logo_logical_name_has_the_scale_set_at_the_right_sizes(self):
        visual = self.root.find("m:Applications/m:Application/uap:VisualElements", NS)
        self.assertIsNotNone(visual)
        tile = visual.find("uap:DefaultTile", NS)
        self.assertIsNotNone(tile)
        properties_logo = self.root.find("m:Properties/m:Logo", NS)
        self.assertIsNotNone(properties_logo)

        logical_assets = {
            properties_logo.text: (50, 50),
            visual.attrib["Square150x150Logo"]: (150, 150),
            visual.attrib["Square44x44Logo"]: (44, 44),
            tile.attrib["Wide310x150Logo"]: (310, 150),
        }
        self.assertEqual(len(logical_assets), 4)
        for logical, (base_width, base_height) in logical_assets.items():
            logical = logical.replace("\\", "/")
            self.assertTrue(logical.startswith("assets/icon-"), logical)
            stem = Path(logical).stem
            self.assertFalse((ROOT / "assets" / f"{stem}.png").exists(), f"{stem}.png should be logical, not physical")
            for scale, multiplier in SCALES.items():
                path = ROOT / "assets" / f"{stem}.scale-{scale}.png"
                self.assertTrue(path.is_file(), f"missing {path.relative_to(ROOT)}")
                self.assertEqual(
                    png_size(path),
                    (int(base_width * multiplier + 0.5), int(base_height * multiplier + 0.5)),
                    path.name,
                )

    def test_app_targetsize_icons_cover_plated_and_unplated_forms(self):
        expected_sizes = (16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 256)
        for size in expected_sizes:
            for suffix in ("", "_altform-unplated", "_altform-lightunplated"):
                path = ROOT / "assets" / f"icon-app.targetsize-{size}{suffix}.png"
                self.assertTrue(path.is_file(), f"missing {path.relative_to(ROOT)}")
                self.assertEqual(png_size(path), (size, size), path.name)

    def test_store_package_carriers_and_release_audit_shape_are_present(self):
        for required in (
            "ebirforms-no-self-update",
            "ebirforms-store-package",
            "resources.pri",
            "MakePri.exe was not found in the newest Windows SDK",
            "The Store package is never signed here",
            "SHA256SUMS-windows-store-x64.txt",
        ):
            self.assertIn(required, self.package_msix + self.package_windows)
        self.assertNotIn("if (Test-Path $makePri)", self.package_msix)

        store_job = re.search(r"(?ms)^  build-windows-store:\n(.*?)(?=^  [a-z][a-z0-9-]*:\n|\Z)", self.release)
        self.assertIsNotNone(store_job)
        self.assertIn("store: true", store_job.group(1))
        self.assertNotIn("WINDOWS_CERTIFICATE_PFX", store_job.group(1))

        store_step = re.search(r"(?ms)^      - name: Check the Store package against STORE_GMAIL\n(.*?)(?=^      - name:|\Z)", self.release_windows)
        self.assertIsNotNone(store_step)
        step = store_step.group(1)
        self.assertIn("python scripts/audit_google_client.py --self-test", step)
        self.assertIn("python scripts/audit_google_client.py $expect $msix[0].FullName", step)
        self.assertIn("if: ${{ inputs.store }}", self.release_windows)


if __name__ == "__main__":
    unittest.main()
