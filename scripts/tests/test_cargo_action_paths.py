"""The cargo action's `uses:` path matches its job's checkout of the app repository (#801).

The composite action lives in this repository at .github/actions/cargo. A local `uses: ./...` resolves against the
workspace root, so a job that checks the app repository out with `path: buwiz-forms` must reference
`./buwiz-forms/.github/actions/cargo`, and one that checks it out at the root `./.github/actions/cargo` — and the
checkout must come first. The Windows Setup job broke on exactly this. These tests parse every workflow and assert the
correspondence so it cannot regress.
"""
from __future__ import annotations

import re
import unittest
from pathlib import Path


REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
WORKFLOWS_DIR = REPOSITORY_ROOT / ".github" / "workflows"

ROOT_USES = "./.github/actions/cargo"
SUBDIR_USES = "./buwiz-forms/.github/actions/cargo"


def jobs_of(text):
    """{job name: body} of a workflow's text. Job-level `uses:` of a reusable workflow has no steps and no dash."""
    match = re.search(r"^jobs:\n", text, re.M)
    if not match:
        return {}
    parts = re.split(r"\n  ([A-Za-z_][\w-]*):\n", "\n" + text[match.end():])
    return {parts[i]: parts[i + 1] for i in range(1, len(parts), 2)}


def events_of(job_body):
    """Ordered ('checkout', path) and ('cargo', uses-path) events of one job's steps.

    A step's block ends at the next line no deeper than its `- uses:` line; the checkout's `path:` inside its
    `with:` block is the repository's destination (absent: the workspace root)."""
    events = []
    lines = job_body.splitlines()
    i = 0
    while i < len(lines):
        line = lines[i]
        stripped = line.strip()
        indent = len(line) - len(line.lstrip())
        if re.match(r"(?:- )?uses: actions/checkout@", stripped):
            path = "."
            j = i + 1
            while j < len(lines):
                nxt = lines[j]
                if nxt.strip():
                    nindent = len(nxt) - len(nxt.lstrip())
                    # The step ends at a shallower line (a comment or a job key) or at the next step's dash.
                    if nindent < indent or (nindent <= indent and re.match(r"-\s", nxt.strip())):
                        break
                    found = re.match(r"path:\s*(\S+)\s*$", nxt.strip())
                    if found:
                        path = found.group(1)
                j += 1
            events.append(("checkout", path))
        elif "uses: " in stripped and "/actions/cargo" in stripped:
            events.append(("cargo", stripped.split("uses: ", 1)[1].strip()))
        i += 1
    return events


class CargoActionPathTests(unittest.TestCase):
    def test_every_cargo_use_matches_its_jobs_app_checkout(self):
        seen = []
        for workflow in sorted(WORKFLOWS_DIR.glob("*.yml")):
            text = workflow.read_text(encoding="utf-8")
            for job, body in jobs_of(text).items():
                events = events_of(body)
                cargo_events = [event for event in events if event[0] == "cargo"]
                if not cargo_events:
                    continue
                checkouts = [event for event in events if event[0] == "checkout"]
                for kind, uses in cargo_events:
                    position = events.index(("cargo", uses))
                    app_checkout = None
                    for kind_before, path in events[:position]:
                        if kind_before == "checkout" and path in (".", "buwiz-forms"):
                            app_checkout = path
                    where = f"{workflow.name} job {job}"
                    self.assertIsNotNone(
                        app_checkout,
                        f"{where}: the cargo action is used with no checkout of the app repository before it",
                    )
                    expected = SUBDIR_USES if app_checkout == "buwiz-forms" else ROOT_USES
                    self.assertEqual(
                        uses,
                        expected,
                        f"{where}: the app repository is checked out at {app_checkout!r}, so the cargo action "
                        f"must be {expected} (the workspace root is not the repository)",
                    )
                    seen.append(where)
        self.assertTrue(seen, "no workflow uses the cargo action at all — the test lost its subject")

    def test_the_action_file_exists_where_the_uses_point(self):
        for relative in (".github/actions/cargo/action.yml",):
            self.assertTrue((REPOSITORY_ROOT / relative).is_file(), f"{relative} is missing")

    def test_github_hosted_windows_junctions_cargo_targets_to_d_before_cache(self):
        action = (REPOSITORY_ROOT / ".github/actions/cargo/action.yml").read_text(encoding="utf-8")
        junction_pos = action.find("New-Item -ItemType Junction -Path $targets -Target $dest")
        cache_pos = action.find("- name: Cache dependencies")
        restore_pos = action.find("- name: Restore dependencies")
        self.assertGreater(junction_pos, 0)
        self.assertIn("runner.os == 'Windows' && runner.environment == 'github-hosted'", action)
        self.assertIn("$dest = 'D:\\cargo-targets'", action)
        self.assertLess(junction_pos, cache_pos)
        self.assertLess(junction_pos, restore_pos)


if __name__ == "__main__":
    unittest.main()
