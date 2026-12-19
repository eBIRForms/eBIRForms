import pathlib
import unittest


ROOT = pathlib.Path(__file__).resolve().parents[2]


class PrintOracleFeatureTests(unittest.TestCase):
    def test_oracle_is_non_default_and_release_builds_exclude_it(self):
        nsh_cargo = (ROOT / "nsh" / "Cargo.toml").read_text()
        api_cargo = (ROOT / "crates" / "bir-app-api" / "Cargo.toml").read_text()
        print_cargo = (ROOT / "crates" / "bir-print" / "Cargo.toml").read_text()
        self.assertIn('print-oracle = ["bir-app-api/print-oracle", "bir-print/print-oracle"]', nsh_cargo)
        self.assertIn('required-features = ["print-oracle"]', nsh_cargo)
        self.assertIn('print-oracle = ["bir-core/print-oracle", "bir-print/print-oracle"]', api_cargo)
        self.assertIn("print-oracle = []", print_cargo)
        core_cargo = (ROOT / "crates" / "bir-core" / "Cargo.toml").read_text()
        self.assertIn("print-oracle = []", core_cargo)
        features = nsh_cargo.split("[features]", 1)[1]
        default = next(line for line in features.splitlines() if line.startswith("default ="))
        self.assertNotIn("print-oracle", default)

    def test_save_path_redirect_is_not_in_plain_release_builds(self):
        print_rs = (ROOT / "nsh" / "src" / "print.rs").read_text()
        self.assertIn(
            '#[cfg(any(debug_assertions, feature = "print-oracle"))]\nfn save_target_environment',
            print_rs,
        )
        self.assertIn(
            '#[cfg(not(any(debug_assertions, feature = "print-oracle")))]\nfn save_target_environment',
            print_rs,
        )

    def test_blank_oracle_pin_test_is_a_macos_ci_gate(self):
        workflow = (ROOT / ".github" / "workflows" / "nsh.yml").read_text()
        self.assertIn("Print oracle pins match the committed blank oracle", workflow)
        self.assertIn("--features print-oracle --test print_oracle", workflow)
        self.assertIn("wkwebview_blank_v2_oracle_matches_committed_pins", workflow)

    def test_oracle_code_is_feature_gated(self):
        self.assertIn('#[cfg(feature = "print-oracle")]\npub mod print_oracle;', (ROOT / "nsh" / "src" / "lib.rs").read_text())
        official_xml = (ROOT / "crates" / "bir-core" / "src" / "official_xml.rs").read_text()
        self.assertIn(
            '#[cfg(feature = "print-oracle")]\npub fn print_zero_default_keys',
            official_xml,
        )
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
