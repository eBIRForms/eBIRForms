"""Regression guards for the A8 profile-details UI and its guarded agent host wrapper."""
from pathlib import Path
import unittest


REPO = Path(__file__).resolve().parents[2]


class A8ProfileDetailsUiTest(unittest.TestCase):
    def test_put_back_does_not_dismiss_every_notice(self):
        source = (REPO / "nsh/screens/taxpayer/ProfileTab.tsx").read_text(encoding="utf-8")
        put_back = source.split("const putBack = (field: string) => {", 1)[1].split("const label =", 1)[0]
        self.assertIn('profile_details_merge_apply', put_back)
        self.assertNotIn(
            'profile_details_notice_seen',
            put_back,
            "putting one value back must not clear the TIN's other notices",
        )

    def test_notice_actions_read_the_branch_at_click_time(self):
        source = (REPO / "nsh/screens/taxpayer/ProfileTab.tsx").read_text(encoding="utf-8")
        sync_line = source.split("function AccountSyncLine() {", 1)[1].split("function TaxpayerRead", 1)[0]
        self.assertNotIn(
            "mountedTin",
            sync_line,
            "the branch switcher reuses the line; a mount-time TIN writes the wrong profile",
        )
        self.assertIn("const key = tin();", sync_line)
        self.assertIn('const key = tin() ?? "";', sync_line)

    def test_agent_wrapper_metadata_names_the_fixture_features_it_builds(self):
        for name in ("cargo-with-agent.sh", "cargo-with-agent.cmd"):
            source = (REPO / "nsh/agent" / name).read_text(encoding="utf-8")
            header = "\n".join(source.splitlines()[:6])
            self.assertIn("`agent` feature", header, name)
            self.assertIn("guarded e2e agent host", header, name)
            self.assertIn("app_nsh_app_ebirforms/agent,app_nsh_app_ebirforms/test-support", source, name)


if __name__ == "__main__":
    unittest.main()
