import pathlib
import unittest


ROOT = pathlib.Path(__file__).resolve().parents[2]


class PrintOracleFeatureTests(unittest.TestCase):
    def test_oracle_is_non_default_and_release_builds_exclude_it(self):
        nsh_cargo = (ROOT / "nsh" / "Cargo.toml").read_text()
        api_cargo = (ROOT / "crates" / "bir-app-api" / "Cargo.toml").read_text()
        self.assertIn('print-oracle = ["bir-app-api/print-oracle", "dep:sha2"]', nsh_cargo)
        self.assertIn('sha2 = { version = "0.10", optional = true }', nsh_cargo)
        self.assertIn('required-features = ["print-oracle"]', nsh_cargo)
        self.assertIn("print-oracle = []", api_cargo)
        features = nsh_cargo.split("[features]", 1)[1]
        default = next(line for line in features.splitlines() if line.startswith("default ="))
        self.assertNotIn("print-oracle", default)

    def test_oracle_code_is_feature_gated(self):
        self.assertIn('#[cfg(feature = "print-oracle")]\npub mod print_oracle;', (ROOT / "nsh" / "src" / "lib.rs").read_text())
        screen = (ROOT / "crates" / "bir-app-api" / "src" / "screen_form_module.rs").read_text()
        for needle in [
            "pub fn official_print_document(",
            "pub fn print_document_for_draft(",
            "pub fn print_document_for_sample_draft(",
        ]:
            at = screen.index(needle)
            self.assertIn('#[cfg(feature = "print-oracle")]', screen[max(0, at - 120):at])


if __name__ == "__main__":
    unittest.main()
