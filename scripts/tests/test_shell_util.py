"""The bash-resolution logic of shell_util, unit-tested on any OS (the Windows lane proves it for real in CI)."""

import unittest

from shell_util import git_bash_candidates, script_bash


class GitBashCandidatesTests(unittest.TestCase):
    def test_a_git_in_cmd_yields_its_installs_bin_and_usr_bin_first(self):
        candidates = git_bash_candidates("C:\\Program Files\\Git\\cmd\\git.exe", {})
        self.assertEqual(candidates[:2], ["C:\\Program Files\\Git\\bin\\bash.exe",
                                          "C:\\Program Files\\Git\\usr\\bin\\bash.exe"])

    def test_program_files_folders_follow(self):
        candidates = git_bash_candidates(None, {"ProgramFiles": "C:\\Program Files",
                                                "ProgramFiles(x86)": "C:\\Program Files (x86)"})
        self.assertIn("C:\\Program Files\\Git\\bin\\bash.exe", candidates)
        self.assertIn("C:\\Program Files (x86)\\Git\\usr\\bin\\bash.exe", candidates)

    def test_a_git_not_in_cmd_yields_no_install_candidates(self):
        self.assertEqual(git_bash_candidates("C:\\tools\\git.exe", {}), [])

    def test_forward_slash_git_path_is_normalized(self):
        candidates = git_bash_candidates("C:/Program Files/Git/cmd/git.exe", {})
        self.assertEqual(candidates[0], "C:\\Program Files\\Git\\bin\\bash.exe")


class ScriptBashTests(unittest.TestCase):
    def test_off_windows_it_is_path_resolution(self):
        resolved = script_bash(os_name="posix", which=lambda name: f"/bin/{name}")
        self.assertEqual(resolved, "/bin/bash")

    def test_on_windows_the_first_existing_candidate_wins(self):
        environ = {"ProgramFiles": "C:\\Program Files"}
        resolved = script_bash(
            os_name="nt",
            environ=environ,
            which=lambda name: "C:\\Program Files\\Git\\cmd\\git.exe" if name == "git" else None,
            is_file=lambda path: path == "C:\\Program Files\\Git\\usr\\bin\\bash.exe",
        )
        self.assertEqual(resolved, "C:\\Program Files\\Git\\usr\\bin\\bash.exe")

    def test_a_symlinked_git_is_resolved_to_its_installation_first(self):
        # A git reached through a symlink (a user shim folder) sits in no cmd/, but its target does (#753).
        resolved = script_bash(
            os_name="nt",
            environ={},
            which=lambda name: "C:\\shims\\git.exe" if name == "git" else None,
            is_file=lambda path: path == "C:\\Program Files\\Git\\bin\\bash.exe",
            realpath=lambda path: "C:\\Program Files\\Git\\cmd\\git.exe" if path == "C:\\shims\\git.exe" else path,
        )
        self.assertEqual(resolved, "C:\\Program Files\\Git\\bin\\bash.exe")

    def test_on_windows_without_any_candidate_it_is_none_never_wsl(self):
        resolved = script_bash(os_name="nt", environ={}, which=lambda name: None,
                               is_file=lambda path: False)
        self.assertIsNone(resolved)


if __name__ == "__main__":
    unittest.main()
