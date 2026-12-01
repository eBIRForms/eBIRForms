"""scripts/ci_batch.py (several pull requests proven together), against throwaway local git repositories.

No network: "origin" is a bare repository in a temporary folder, its refs/pull/<n>/head refs are set by hand, and
GitHub is a fake that returns the JSON shapes `gh` returns.
"""

from __future__ import annotations

import importlib.util
import io
import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]

spec = importlib.util.spec_from_file_location("ci_batch", ROOT / "scripts/ci_batch.py")
ci_batch = importlib.util.module_from_spec(spec)
assert spec.loader is not None
sys.modules["ci_batch"] = ci_batch  # dataclasses look their module up here
spec.loader.exec_module(ci_batch)

plan_spec = importlib.util.spec_from_file_location("ci_plan_for_batch_test", ROOT / "scripts/ci_plan.py")
ci_plan = importlib.util.module_from_spec(plan_spec)
assert plan_spec.loader is not None
plan_spec.loader.exec_module(ci_plan)


class FakeGitHub(ci_batch.GitHub):
    repo = "hexuria/buwiz-forms"

    def __init__(self, origin: Path):
        super().__init__(self.repo)
        self.origin = origin
        self.overrides: dict = {}
        self.run_list: list = []
        self.job_lists: dict = {}
        self.check_runs_by_sha: dict = {}
        self.check_run_reads: list = []
        self.workflow_runs_by_sha: dict = {}
        self.job_pages: dict = {}
        self.job_logs: dict = {}
        self.api_reads: list = []
        self.unproven_heads: set = set()
        self.synthetic_ci: dict = {}

    def sha(self, ref: str) -> str:
        return subprocess.run(["git", "rev-parse", ref], cwd=self.origin, capture_output=True, text=True,
                              check=True).stdout.strip()

    def add_synthetic_ci_proof(self, sha: str) -> dict:
        """A default green ci.yml test-lane proof, like the default green ci-ok, for tests not about that gate."""
        run_id = 900000000 + len(self.synthetic_ci)
        branch = "test/linux-windows/synthetic"
        changed = ["scripts/ci_batch.py"]
        plan = ci_plan.decide(event="push", ref=f"refs/heads/{branch}", branch=branch, changed=changed)
        run = dict(id=run_id, name="CI", head_sha=sha, status="completed", conclusion="success", event="push",
                   head_branch=branch, path=".github/workflows/ci.yml", run_attempt=1)
        plan_id = run_id * 1000 + 999
        jobs = [dict(id=plan_id, name="changes", status="completed", conclusion="success", steps=[])]
        for index, system in enumerate(("linux", "windows")):
            os_name = ci_plan.CHECK_OS[system]["test_os"]
            jobs.append(dict(id=run_id * 1000 + 100 + index, name=f"workspace tests ({os_name})",
                             status="completed", conclusion="success", steps=[]))
        jobs.append(dict(id=run_id * 1000 + 1, name="tests-ok", status="completed", conclusion="success", steps=[]))
        values = ci_plan.outputs(plan)
        lines = [f"lane: {plan['lane']}", *plan["reasons"]] + [f"{name}: {value}" for name, value in values.items()]
        self.job_logs[plan_id] = "\n".join(lines) + "\n"
        self.job_lists[run_id] = jobs
        self.workflow_runs_by_sha.setdefault(sha, []).append(run)
        self.synthetic_ci[sha] = run_id
        return run

    def _gh(self, *args: str) -> str:
        if len(args) >= 2 and args[0] == "api":
            endpoint = args[1]
            self.api_reads.append(endpoint)
            runs = re.fullmatch(rf"repos/{re.escape(self.repo)}/actions/workflows/([^/]+)/runs"
                                rf"\?head_sha=([0-9a-f]{{40}})&per_page=100", endpoint)
            if runs:
                workflow_file, sha = runs.group(1), runs.group(2)
                existing = self.workflow_runs_by_sha.get(sha, [])
                if (workflow_file == "ci.yml" and sha not in self.unproven_heads
                        and not any(run.get("path") == ".github/workflows/ci.yml" for run in existing)):
                    self.add_synthetic_ci_proof(sha)
                    existing = self.workflow_runs_by_sha.get(sha, [])
                return json.dumps({"workflow_runs": existing})
            jobs = re.fullmatch(rf"repos/{re.escape(self.repo)}/actions/runs/(\d+)/jobs\?per_page=100&page=(\d+)",
                                endpoint)
            if jobs:
                run_id, page = int(jobs.group(1)), int(jobs.group(2))
                pages = self.job_pages.get(run_id, [self.job_lists.get(run_id, [])])
                entries = pages[page - 1] if page <= len(pages) else []
                total = sum(len(part) for part in pages)
                return json.dumps({"total_count": total, "jobs": entries})
            log = re.fullmatch(rf"repos/{re.escape(self.repo)}/actions/jobs/(\d+)/logs", endpoint)
            if log:
                return self.job_logs[int(log.group(1))]
        raise AssertionError(f"the fake GitHub does not know: {' '.join(args)}")

    def pull(self, number: int) -> dict:
        data = dict(number=number, headRefOid=self.sha(f"refs/pull/{number}/head"), baseRefName="main",
                    isDraft=False, state="OPEN", title=f"Change {number}", body=f"Body for change {number}")
        data.update(self.overrides.get(number, {}))
        return data

    def check_runs(self, sha: str):
        self.check_run_reads.append(sha)
        if sha in self.check_runs_by_sha:
            return self.check_runs_by_sha[sha]
        return [dict(name="ci-ok", head_sha=sha, status="completed", conclusion="success", id=1,
                     started_at="2026-11-27T10:00:00Z")]

    def main(self):
        return self.sha("refs/heads/main"), self.sha("refs/heads/main^{tree}")

    def runs(self, branch: str, workflow=None):
        if workflow is None:
            return self.run_list
        path = f".github/workflows/{workflow}"
        return [run for run in self.run_list if run.get("workflowFile") == path]

    def jobs(self, run_id: int):
        return self.job_lists.get(run_id, [])


class Repos:
    """origin (bare) and a clone to write commits in."""

    def __init__(self, temp: Path):
        self.origin, self.work = temp / "origin.git", temp / "work"
        git(temp, "init", "-q", "--bare", "-b", "main", str(self.origin))
        git(temp, "clone", "-q", str(self.origin), str(self.work))
        git(self.work, "symbolic-ref", "HEAD", "refs/heads/main")
        self.write({"a.txt": "one\ntwo\nthree\n", "b.txt": "b\n", "c.txt": "c\n"}, "start")
        git(self.work, "push", "-q", "origin", "main")

    def write(self, files: dict, message: str) -> str:
        for name, text in files.items():
            path = self.work / name
            if text is None:
                path.unlink()
            else:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text, encoding="utf-8")
        git(self.work, "add", "-A")
        git(self.work, "commit", "-q", "-m", message)
        return git(self.work, "rev-parse", "HEAD")

    def pull_request(self, number: int, start: str, *commits: dict) -> str:
        """A branch from `start` with one commit per dict, published as refs/pull/<number>/head."""
        git(self.work, "checkout", "-q", "--detach", start)
        head = start
        for i, files in enumerate(commits):
            head = self.write(files, f"pr {number} step {i}")
        git(self.work, "push", "-q", "origin", f"+{head}:refs/pull/{number}/head")
        git(self.work, "checkout", "-q", "main")
        return head

    def advance_main(self, files: dict) -> str:
        git(self.work, "checkout", "-q", "main")
        sha = self.write(files, "main moves")
        git(self.work, "push", "-q", "origin", "main")
        return sha


def git(cwd: Path, *args: str) -> str:
    return subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True, check=True).stdout.strip()


class BatchTestCase(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.temp = Path(temp.name)
        # Nobody's own git settings (signing, hooks, default branch) reach these repositories.
        empty = self.temp / "gitconfig"
        empty.write_text("", encoding="utf-8")
        env = mock.patch.dict(os.environ, {
            "GIT_CONFIG_GLOBAL": str(empty), "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@example.invalid",
            "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@example.invalid",
        })
        env.start()
        self.addCleanup(env.stop)
        self.repos = Repos(self.temp)
        self.base = git(self.repos.work, "rev-parse", "main")
        self.github = FakeGitHub(self.repos.origin)
        self.git = ci_batch.Git(str(self.repos.work), "origin")
        self.lines: list = []

    def build(self, *numbers: int, system: str = "linux-windows"):
        return ci_batch.build(self.git, self.github, system, list(numbers), say=self.lines.append)

    def main(self, *args: str) -> tuple[int, str]:
        output = io.StringIO()
        cwd = os.getcwd()
        os.chdir(self.repos.work)
        try:
            with mock.patch.object(ci_batch, "GitHub", return_value=self.github), \
                    mock.patch.dict(os.environ, {"CI_TEST_REMOTE": "origin"}), redirect_stdout(output):
                code = ci_batch.main(list(args))
        finally:
            os.chdir(cwd)
        return code, output.getvalue()

    def github_squashes(self, *heads: str) -> str:
        """What merging each pull request with `gh pr merge --squash` in turn gives, by porcelain: `git merge
        --squash` takes the same merge base (the head's and the current main's), then one commit on main."""
        check = self.temp / "check"
        git(self.repos.work, "worktree", "add", "-q", "--detach", str(check), self.base)
        for head in heads:
            git(check, "merge", "-q", "--squash", head)
            git(check, "commit", "-q", "--allow-empty", "-m", f"squash {head}")
        tree = git(check, "rev-parse", "HEAD^{tree}")
        git(self.repos.work, "worktree", "remove", "--force", str(check))
        return tree


class BuildTests(BatchTestCase):
    LABELS = {"macos": "macOS", "linux": "Linux", "windows": "Windows"}

    def suite_run(self, head: str, run_id: int, status: str = "completed", conclusion: str = "success",
                  name: str = "NSH app", event: str = "push", branch: str = "test/linux-windows/change",
                  path: str = ".github/workflows/nsh.yml", attempt: int = 1):
        return dict(id=run_id, name=name, head_sha=head, status=status, conclusion=conclusion, event=event,
                    head_branch=branch, path=path, run_attempt=attempt)

    def shard_job(self, run_id: int, system: str, shard: int, status: str = "completed",
                  conclusion: str = "success"):
        job_id = run_id * 1000 + shard * 10 + ("macos", "linux", "windows").index(system) + 1
        return dict(id=job_id, name=f"NSH app ({self.LABELS[system]}, shard {shard})", status=status,
                    conclusion=conclusion, steps=[])

    def green_jobs(self, run_id: int, systems=("linux", "windows"), shards=None):
        jobs = [dict(id=run_id * 1000 + 999, name="plan", status="completed", conclusion="success", steps=[])]
        wanted = list(range(ci_plan.SHARDS)) if shards is None else list(shards)
        for system in systems:
            jobs.extend(self.shard_job(run_id, system, shard) for shard in wanted)
        return jobs

    def second_attempt_jobs(self, run_id: int):
        jobs = self.green_jobs(run_id)
        for job in jobs:
            job["run_attempt"] = 1
        rerun = next(job for job in jobs if job["name"] == "NSH app (Windows, shard 1)")
        rerun["run_attempt"] = 2
        rerun["id"] += 500000
        return jobs

    def branch_for(self, systems) -> str:
        chosen = tuple(systems)
        if set(chosen) == {"linux", "windows"}:
            return "test/linux-windows/change"
        if set(chosen) == {"macos", "linux", "windows"}:
            return "test/all/change"
        return f"test/{chosen[0]}/change"

    def add_suite_run(self, head: str, run_id: int, systems=("linux", "windows"), branch: str = None,
                      event: str = "push", status: str = "completed", conclusion: str = "success",
                      jobs=None, log: str = None, name: str = "NSH app",
                      path: str = ".github/workflows/nsh.yml", attempt: int = 1):
        branch = branch or self.branch_for(systems)
        run = self.suite_run(head, run_id, status=status, conclusion=conclusion, event=event, branch=branch,
                             name=name, path=path, attempt=attempt)
        self.github.workflow_runs_by_sha.setdefault(head, []).append(run)
        if jobs is None:
            jobs = self.green_jobs(run_id, systems) if status == "completed" and conclusion == "success" else []
        self.github.job_lists[run_id] = jobs
        if log is not None:
            self.github.job_logs[run_id * 1000 + 999] = log
        return run

    def labeled_suite_plan(self, systems, changed):
        wanted = tuple(system for system in ci_plan.SYSTEMS if system in systems)
        labels = {tuple(label_systems): label for label, label_systems in ci_plan.SUITE_LABEL_SYSTEMS.items()}
        return ci_plan.decide(event="pull_request", ref="refs/pull/1/merge", action="labeled",
                              label=labels[wanted], changed=list(changed))

    def labeled_suite_log(self, systems, changed) -> str:
        plan = self.labeled_suite_plan(systems, changed)
        values = ci_plan.outputs(plan)
        lines = [f"lane: {plan['lane']}", *plan["reasons"]]
        lines += [f"{name}: {value}" for name, value in values.items()]
        return "\n".join("2026-11-28T00:00:00.0000000Z " + line for line in lines) + "\n"

    def ci_check_job(self, run_id: int, system: str, conclusion: str = "success"):
        os_name = ci_plan.CHECK_OS[system]["test_os"]
        job_id = run_id * 1000 + 100 + ("macos", "linux", "windows").index(system)
        return dict(id=job_id, name=f"workspace tests ({os_name})", status="completed", conclusion=conclusion,
                    steps=[])

    def add_tests_ok_run(self, head: str, run_id: int, workflow_file: str, *, event: str = "pull_request",
                         job_conclusion: str = "success", systems=("linux", "windows"), changed=None):
        changed = list(changed if changed is not None else ["nsh/src/app.tsx"])
        path = f".github/workflows/{workflow_file}"
        run_conclusion = "success" if job_conclusion == "success" else "failure"
        run = self.suite_run(head, run_id, event=event, branch="feat/change", path=path,
                             conclusion=run_conclusion)
        plan = self.labeled_suite_plan(systems, changed)
        plan_job_id = run_id * 1000 + 999
        plan_job_name = "changes" if workflow_file == "ci.yml" else "plan"
        jobs = [dict(id=plan_job_id, name=plan_job_name, status="completed", conclusion="success", steps=[])]
        if workflow_file == "ci.yml":
            os_to_system = {label: system for system in ci_plan.SYSTEMS for label in ci_plan.check_test_runner_names(system)}
            matrix = json.loads(ci_plan.outputs(plan)["check_matrix"])["include"]
            for entry in matrix:
                jobs.append(self.ci_check_job(run_id, os_to_system[entry["os"]]))
            if plan["installer"]:
                jobs.append(dict(id=run_id * 1000 + 90, name="Build and audit unsigned Windows Setup",
                                 status="completed", conclusion="success", steps=[]))
        else:
            wanted = list(range(plan["shard_count"]))
            for system in plan["nsh_systems"]:
                jobs.extend(self.shard_job(run_id, system, shard) for shard in wanted)
        jobs.append(dict(id=run_id * 1000 + 1, name="tests-ok", status="completed", conclusion=job_conclusion,
                         steps=[]))
        self.github.workflow_runs_by_sha.setdefault(head, []).append(run)
        self.github.job_lists[run_id] = jobs
        self.github.job_logs[plan_job_id] = self.labeled_suite_log(systems, changed)
        return run

    def add_ci_test_push_run(self, head: str, run_id: int, *, job_conclusion: str = "success",
                             systems=("linux", "windows"), changed=None):
        changed = list(changed if changed is not None else ["scripts/ci_batch.py"])
        branch = self.branch_for(systems)
        plan = ci_plan.decide(event="push", ref=f"refs/heads/{branch}", branch=branch, changed=changed)
        run_conclusion = "success" if job_conclusion == "success" else "failure"
        run = self.suite_run(head, run_id, event="push", branch=branch, path=".github/workflows/ci.yml",
                             conclusion=run_conclusion)
        plan_job_id = run_id * 1000 + 999
        jobs = [dict(id=plan_job_id, name="changes", status="completed", conclusion="success", steps=[])]
        os_to_system = {label: system for system in ci_plan.SYSTEMS for label in ci_plan.check_test_runner_names(system)}
        matrix = json.loads(ci_plan.outputs(plan)["check_matrix"])["include"]
        for entry in matrix:
            jobs.append(self.ci_check_job(run_id, os_to_system[entry["os"]]))
        if plan["installer"]:
            jobs.append(dict(id=run_id * 1000 + 90, name="Build and audit unsigned Windows Setup",
                             status="completed", conclusion="success", steps=[]))
        jobs.append(dict(id=run_id * 1000 + 1, name="tests-ok", status="completed", conclusion=job_conclusion,
                         steps=[]))
        values = ci_plan.outputs(plan)
        lines = [f"lane: {plan['lane']}", *plan["reasons"]]
        lines += [f"{name}: {value}" for name, value in values.items()]
        self.github.workflow_runs_by_sha.setdefault(head, []).append(run)
        self.github.job_lists[run_id] = jobs
        self.github.job_logs[plan_job_id] = "\n".join(lines) + "\n"
        return run

    def manual_log(self, systems=("linux", "windows"), suites: str = "all", screens: str = "",
                   shard: str = "all") -> str:
        """The plan job's real log shape: its summary lines, without the workflow's inputs."""
        plan = ci_plan.decide(event="workflow_dispatch", ref="refs/heads/feat/change",
                              systems=",".join(systems), suites=suites, screens=screens, shard=shard)
        values = ci_plan.outputs(plan)
        lines = [f"lane: {plan['lane']}", *plan["reasons"]]
        lines += [f"{name}: {value}" for name, value in values.items()]
        return "\n".join("2026-11-28T00:00:00.0000000Z " + line for line in lines) + "\n"

    def test_workflow_runs_reads_the_nsh_workflow_file_runs_for_the_exact_head_sha(self):
        head = self.repos.pull_request(30, self.base, {"nsh/src/app.tsx": "app\n"})
        run = self.suite_run(head, 456)
        self.github.workflow_runs_by_sha[head] = [run]

        self.assertEqual(self.github.workflow_runs(head), [run])
        self.assertIn(f"repos/hexuria/buwiz-forms/actions/workflows/nsh.yml/runs?head_sha={head}&per_page=100",
                      self.github.api_reads)

    def test_suite_jobs_are_read_past_the_first_page(self):
        first = [dict(id=1000 + i, name=f"job {i}", status="completed", conclusion="success", steps=[])
                 for i in range(100)]
        second = [dict(id=2000, name="job 100", status="completed", conclusion="success", steps=[])]
        self.github.job_pages[777] = [first, second]

        jobs = self.github.suite_jobs(777)

        self.assertEqual(len(jobs), 101)
        self.assertEqual(jobs[-1]["name"], "job 100")
        self.assertIn("repos/hexuria/buwiz-forms/actions/runs/777/jobs?per_page=100&page=1", self.github.api_reads)
        self.assertIn("repos/hexuria/buwiz-forms/actions/runs/777/jobs?per_page=100&page=2", self.github.api_reads)

    def test_needs_suite_agrees_with_the_planner(self):
        cases = [
            (["forms/2556.json"], True),
            (["rust-toolchain.toml"], True),
            ([".github/workflows/nsh.yml"], True),
            (["scripts/ci_plan.py"], True),
            (["scripts/nsh_screen_tests.sh"], True),
            (["crates/bir-core/src/lib.rs"], True),
            (["crates/bir-app-api/src/lib.rs"], True),
            (["nsh/src/app.tsx"], True),
            (["nsh/screens/form.test.tsx"], True),
            (["justfile"], True),
            (["crates/bir-cli/src/main.rs"], False),
            (["crates/bir-mcp/src/main.rs"], False),
            (["nsh/README.md"], False),
            (["nsh/docs/guide.md"], False),
            (["scripts/ci_batch.py"], False),
            (["agent-recipes/smoke.json"], False),
            (["docs/CI.md"], False),
        ]
        for files, expected in cases:
            with self.subTest(files=files):
                plan = ci_plan.decide(event="push", ref="refs/heads/test/linux-windows/x", changed=list(files))
                self.assertEqual(bool(plan["nsh_systems"]), expected)
                self.assertIs(ci_batch.needs_suite(files), expected)

    def test_changed_files_come_from_the_git_diff_and_count_both_names_of_a_rename(self):
        content = "# just\n"
        base = self.repos.advance_main({"justfile": content})
        head = self.repos.pull_request(47, base, {"justfile": None, "x/justfile": content})

        names = self.git.changed_files(base, head)

        self.assertIn("x/justfile", names)
        self.assertIn("justfile", names)
        self.assertTrue(ci_batch.needs_suite(names))
        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(47)
        self.assertIn("missing", str(caught.exception))

    def test_suite_runs_are_chosen_by_workflow_file_not_display_name(self):
        head = self.repos.pull_request(52, self.base, {"nsh/src/app.tsx": "app\n"})
        wrong = self.suite_run(head, 450, name="NSH app", path=".github/workflows/ci.yml")
        right = self.suite_run(head, 451, name="Renamed workflow")
        self.github.workflow_runs_by_sha[head] = [wrong, right]
        self.github.job_lists[451] = self.green_jobs(451)
        self.add_tests_ok_run(head, 452, "ci.yml")

        code, output = self.main("build", "--dry-run", "52")

        self.assertEqual(code, 0)
        self.assertIn(f"#52      {head}  suite 451,452  Change 52", output)

    def test_suite_green_at_the_head_passes_and_the_dry_run_prints_the_run_id(self):
        head = self.repos.pull_request(35, self.base, {"nsh/src/app.tsx": "app\n"})
        self.add_suite_run(head, 456)

        code, output = self.main("build", "--dry-run", "35")

        self.assertEqual(code, 0)
        self.assertEqual(git(self.repos.origin, "for-each-ref", "refs/heads/test"), "")
        self.assertIn(f"#35      {head}  suite 456,{self.github.synthetic_ci[head]}  Change 35", output)

    def test_pull_request_tests_ok_in_both_workflows_counts_as_suite_proof(self):
        head = self.repos.pull_request(80, self.base, {"nsh/src/app.tsx": "app\n"})
        self.add_tests_ok_run(head, 80, "ci.yml")
        self.add_tests_ok_run(head, 81, "nsh.yml")

        code, output = self.main("build", "--dry-run", "80")

        self.assertEqual(code, 0)
        self.assertIn(f"#80      {head}  suite 80,81  Change 80", output)
        self.assertIn(f"repos/hexuria/buwiz-forms/actions/workflows/ci.yml/runs?head_sha={head}&per_page=100",
                      self.github.api_reads)
        self.assertIn(f"repos/hexuria/buwiz-forms/actions/workflows/nsh.yml/runs?head_sha={head}&per_page=100",
                      self.github.api_reads)

    def test_tests_ok_in_only_one_workflow_refuses_and_prints_ci_suite(self):
        head = self.repos.pull_request(81, self.base, {"nsh/src/app.tsx": "app\n"})
        self.github.unproven_heads.add(head)
        self.add_tests_ok_run(head, 82, "nsh.yml")

        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(81)

        text = str(caught.exception)
        self.assertIn(f"#81 at {head}", text)
        self.assertIn("just ci-suite 81", text)
        self.assertNotIn("just ci-test-pr 81", text)
        self.assertEqual(git(self.repos.origin, "for-each-ref", "refs/heads/test"), "")

    def test_tests_ok_must_be_successful_pull_request_jobs_at_the_head(self):
        head = self.repos.pull_request(82, self.base, {"nsh/src/app.tsx": "app\n"})
        for run_id, workflow_file in ((83, "ci.yml"), (84, "nsh.yml")):
            self.add_tests_ok_run(head, run_id, workflow_file, event="push")
        self.add_tests_ok_run(head, 85, "ci.yml", job_conclusion="failure")
        self.add_tests_ok_run(head, 86, "nsh.yml", job_conclusion="cancelled")

        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(82)

        self.assertIn("just ci-suite 82", str(caught.exception))

    def test_a_linux_only_label_run_does_not_satisfy_a_batch_needing_windows(self):
        head = self.repos.pull_request(83, self.base, {"nsh/src/app.tsx": "app\n"})
        self.add_tests_ok_run(head, 90, "ci.yml", systems=("linux",))
        self.add_tests_ok_run(head, 91, "nsh.yml", systems=("linux",))

        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(83)

        text = str(caught.exception)
        self.assertIn("windows", text)
        self.assertIn("just ci-suite 83", text)
        self.assertEqual(git(self.repos.origin, "for-each-ref", "refs/heads/test"), "")

    def test_a_newer_red_label_run_hides_an_older_green_one_at_the_same_head(self):
        head = self.repos.pull_request(84, self.base, {"nsh/src/app.tsx": "app\n"})
        self.add_tests_ok_run(head, 92, "ci.yml")
        self.add_tests_ok_run(head, 93, "nsh.yml")
        self.add_tests_ok_run(head, 94, "ci.yml", job_conclusion="failure")
        self.add_tests_ok_run(head, 95, "nsh.yml", job_conclusion="failure")

        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(84)

        text = str(caught.exception)
        self.assertIn("failed", text)
        self.assertIn("run 94", text)
        self.assertIn("run 95", text)
        self.assertIn("just ci-suite 84", text)
        self.assertEqual(git(self.repos.origin, "for-each-ref", "refs/heads/test"), "")

    def test_the_newest_green_label_run_with_both_needed_systems_is_accepted(self):
        head = self.repos.pull_request(85, self.base, {"nsh/src/app.tsx": "app\n"})
        self.add_tests_ok_run(head, 96, "ci.yml")
        self.add_tests_ok_run(head, 97, "nsh.yml")

        code, output = self.main("build", "--dry-run", "85")

        self.assertEqual(code, 0)
        self.assertIn(f"#85      {head}  suite 96,97  Change 85", output)
        self.assertEqual(git(self.repos.origin, "for-each-ref", "refs/heads/test"), "")

    def test_a_newer_red_label_run_hides_an_older_green_test_push_at_the_same_head(self):
        head = self.repos.pull_request(89, self.base, {"scripts/ci_batch.py": "# batch\n"})
        self.add_ci_test_push_run(head, 120)
        self.add_tests_ok_run(head, 121, "ci.yml", job_conclusion="failure", changed=["scripts/ci_batch.py"])

        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(89)

        text = str(caught.exception)
        self.assertIn("failed", text)
        self.assertIn("run 121", text)
        self.assertIn("just ci-suite 89", text)
        self.assertEqual(git(self.repos.origin, "for-each-ref", "refs/heads/test"), "")

    def test_a_newer_red_test_push_hides_an_older_green_label_run_at_the_same_head(self):
        head = self.repos.pull_request(90, self.base, {"scripts/ci_batch.py": "# batch\n"})
        self.add_tests_ok_run(head, 122, "ci.yml", changed=["scripts/ci_batch.py"])
        self.add_ci_test_push_run(head, 123, job_conclusion="failure")

        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(90)

        text = str(caught.exception)
        self.assertIn("failed", text)
        self.assertIn("run 123", text)
        self.assertIn("just ci-suite 90", text)
        self.assertEqual(git(self.repos.origin, "for-each-ref", "refs/heads/test"), "")

    def test_suite_missing_refuses_with_the_ci_suite_command(self):
        head = self.repos.pull_request(36, self.base, {"nsh/src/app.tsx": "app\n"})

        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(36)

        text = str(caught.exception)
        self.assertIn("refused by the test suite gate", text)
        self.assertIn(f"#36 at {head}", text)
        self.assertIn("linux missing (no run)", text)
        self.assertIn("windows missing (no run)", text)
        self.assertIn("start it with: just ci-suite 36", text)
        self.assertIn("nothing was pushed", text)
        self.assertEqual(git(self.repos.origin, "for-each-ref", "refs/heads/test"), "")

    def test_suite_newest_failed_while_an_older_one_passed_refuses(self):
        head = self.repos.pull_request(37, self.base, {"crates/bir-core/src/lib.rs": "core\n"})
        self.add_suite_run(head, 10)
        failed_jobs = self.green_jobs(11)
        failed_jobs[1]["conclusion"] = "failure"
        self.add_suite_run(head, 11, conclusion="failure", jobs=failed_jobs)

        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(37)

        text = str(caught.exception)
        self.assertIn("#37", text)
        self.assertIn("failed", text)
        self.assertIn("run 11", text)
        self.assertEqual(git(self.repos.origin, "for-each-ref", "refs/heads/test"), "")

    def test_suite_in_progress_refuses_as_running(self):
        head = self.repos.pull_request(38, self.base, {"Cargo.toml": "[workspace]\n"})
        self.add_suite_run(head, 12, status="in_progress", conclusion=None, jobs=[])

        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(38)

        self.assertIn("running", str(caught.exception))
        self.assertEqual(git(self.repos.origin, "for-each-ref", "refs/heads/test"), "")

    def test_a_scripts_only_pull_request_with_only_the_quick_ci_ok_refuses(self):
        head = self.repos.pull_request(39, self.base, {"scripts/ci_batch.py": "# batch\n"})
        self.github.unproven_heads.add(head)

        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(39)

        text = str(caught.exception)
        self.assertIn(f"#39 at {head}", text)
        self.assertIn("ci.yml tests-ok is not green", text)
        self.assertIn("just ci-suite 39", text)
        self.assertIn("nothing was pushed", text)
        self.assertEqual(git(self.repos.origin, "for-each-ref", "refs/heads/test"), "")
        self.assertFalse(any("actions/workflows/nsh.yml" in endpoint for endpoint in self.github.api_reads))

    def test_a_scripts_only_pull_request_with_a_green_ci_suite_run_for_the_needed_systems_passes(self):
        head = self.repos.pull_request(86, self.base, {"scripts/ci_batch.py": "# batch\n"})
        self.add_tests_ok_run(head, 98, "ci.yml", changed=["scripts/ci_batch.py"])

        code, output = self.main("build", "--dry-run", "86")

        self.assertEqual(code, 0)
        self.assertIn(f"#86      {head}  suite 98  Change 86", output)
        self.assertFalse(any("actions/workflows/nsh.yml" in endpoint for endpoint in self.github.api_reads))

    def test_a_scripts_only_pull_request_with_a_green_ci_test_lane_push_passes(self):
        head = self.repos.pull_request(88, self.base, {"scripts/ci_batch.py": "# batch\n"})
        run = self.github.add_synthetic_ci_proof(head)

        code, output = self.main("build", "--dry-run", "88")

        self.assertEqual(run["event"], "push")
        self.assertTrue(run["head_branch"].startswith("test/"))
        self.assertEqual(code, 0)
        self.assertIn(f"#88      {head}  suite {run['id']}  Change 88", output)
        self.assertFalse(any("actions/workflows/nsh.yml" in endpoint for endpoint in self.github.api_reads))

    def test_a_docs_only_suite_run_that_planned_no_test_jobs_is_accepted(self):
        head = self.repos.pull_request(87, self.base, {"docs/CI.md": "# CI\n"})
        self.add_tests_ok_run(head, 99, "ci.yml", changed=["docs/CI.md"])

        code, output = self.main("build", "--dry-run", "87")

        self.assertEqual(code, 0)
        jobs = self.github.job_lists[99]
        self.assertEqual([job["name"] for job in jobs], ["changes", "tests-ok"])
        self.assertIn(f"#87      {head}  suite 99  Change 87", output)

    def test_allow_unsuited_lets_one_through_prints_it_and_records_it(self):
        head = self.repos.pull_request(40, self.base, {"nsh/src/app.tsx": "app\n"})

        code, output = self.main("build", "40", "--allow-unsuited", "40")

        branch = "test/linux-windows/batch-40"
        pushed = git(self.repos.origin, "rev-parse", f"refs/heads/{branch}")
        self.assertEqual(code, 0)
        self.assertRegex(pushed, r"^[0-9a-f]{40}$")
        self.assertIn(f"*** ALLOW-UNSUITED: #40 at {head}; skipping the test suite gate ***", output)
        message = git(self.repos.work, "log", "-1", "--format=%B", pushed)
        self.assertIn(f"Batch-Allow-Unsuited: 40 {head}", message)
        self.assertFalse(any("actions/workflows/nsh.yml" in endpoint for endpoint in self.github.api_reads))

    def test_allow_unsuited_outside_the_batch_warns_and_the_build_goes_on(self):
        self.repos.pull_request(41, self.base, {"scripts/ci_batch.py": "# batch\n"})

        code, output = self.main("build", "41", "--allow-unsuited", "42")

        self.assertEqual(code, 0)
        self.assertIn("*** WARNING: --allow-unsuited #42 is not in the batch; the build goes on ***", output)

    def test_suite_refusals_name_every_pull_request_in_one_message(self):
        missing = self.repos.pull_request(44, self.base, {"nsh/src/app.tsx": "app\n"})
        failed = self.repos.pull_request(45, self.base, {"justfile": "# just\n"})
        failed_jobs = self.green_jobs(99)
        failed_jobs[1]["conclusion"] = "failure"
        self.add_suite_run(failed, 99, conclusion="failure", jobs=failed_jobs)

        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(44, 45)

        text = str(caught.exception)
        self.assertEqual(text.count("refused by the test suite gate"), 1)
        self.assertIn(f"#44 at {missing}", text)
        self.assertIn(f"#45 at {failed}", text)
        self.assertIn("missing", text)
        self.assertIn("failed", text)
        self.assertIn("just ci-suite 44", text)
        self.assertIn("just ci-suite 45", text)

    def test_a_newer_other_system_run_does_not_hide_a_red_needed_system(self):
        head = self.repos.pull_request(60, self.base, {"nsh/src/app.tsx": "app\n"})
        self.add_suite_run(head, 10, systems=("linux",))
        windows_jobs = self.green_jobs(11, ("windows",))
        windows_jobs[1]["conclusion"] = "failure"
        self.add_suite_run(head, 11, systems=("windows",), conclusion="failure", jobs=windows_jobs)
        self.add_suite_run(head, 12, systems=("macos",))

        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(60)

        text = str(caught.exception)
        self.assertIn("windows failed (run 11)", text)
        self.assertNotIn("linux failed", text)
        self.assertNotIn("macos failed", text)

    def test_a_newer_other_system_run_does_not_hide_a_missing_needed_system(self):
        head = self.repos.pull_request(61, self.base, {"nsh/src/app.tsx": "app\n"})
        self.add_suite_run(head, 20, systems=("linux",))
        self.add_suite_run(head, 21, systems=("macos",))

        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(61)

        self.assertIn("windows missing (no run)", str(caught.exception))

    def test_a_success_with_every_app_job_skipped_is_missing(self):
        head = self.repos.pull_request(62, self.base, {"nsh/src/app.tsx": "app\n"})
        jobs = [dict(job, conclusion="skipped") for job in self.green_jobs(30)]
        self.add_suite_run(head, 30, jobs=jobs)

        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(62)

        text = str(caught.exception)
        self.assertIn("linux missing (run 30)", text)
        self.assertIn("windows missing (run 30)", text)

    def test_a_partial_manual_run_is_refused_as_partial(self):
        head = self.repos.pull_request(63, self.base, {"nsh/src/app.tsx": "app\n"})
        log = self.manual_log(screens="screens/form/**")
        self.add_suite_run(head, 40, event="workflow_dispatch", branch="feat/change", log=log)

        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(63)

        text = str(caught.exception)
        self.assertIn("linux partial (run 40)", text)
        self.assertIn("windows partial (run 40)", text)

    def test_a_manual_run_whose_plan_log_cannot_be_read_is_refused_as_partial(self):
        head = self.repos.pull_request(69, self.base, {"nsh/src/app.tsx": "app\n"})
        self.add_suite_run(head, 45, event="workflow_dispatch", branch="feat/change")

        with mock.patch.object(self.github, "job_log", side_effect=ci_batch.BatchError("log missing")):
            with self.assertRaises(ci_batch.BatchError) as caught:
                self.build(69)

        text = str(caught.exception)
        self.assertIn("linux partial (run 45)", text)
        self.assertIn("windows partial (run 45)", text)

    def test_a_full_manual_run_passes(self):
        head = self.repos.pull_request(64, self.base, {"nsh/src/app.tsx": "app\n"})
        self.add_suite_run(head, 41, event="workflow_dispatch", branch="feat/change", log=self.manual_log())

        code, output = self.main("build", "--dry-run", "64")

        self.assertEqual(code, 0)
        self.assertIn(f"#64      {head}  suite 41,{self.github.synthetic_ci[head]}  Change 64", output)

    def test_two_runs_together_covering_both_systems_pass(self):
        head = self.repos.pull_request(65, self.base, {"nsh/src/app.tsx": "app\n"})
        self.add_suite_run(head, 42, systems=("linux",))
        self.add_suite_run(head, 43, systems=("windows",))
        self.add_suite_run(head, 44, systems=("macos",))

        code, output = self.main("build", "--dry-run", "65")

        self.assertEqual(code, 0)
        self.assertIn("suite 42,43", output)

    def test_a_missing_shard_is_missing(self):
        head = self.repos.pull_request(66, self.base, {"nsh/src/app.tsx": "app\n"})
        jobs = [job for job in self.green_jobs(50)
                if job["name"] != f"NSH app (Windows, shard {ci_plan.SHARDS - 1})"]
        self.add_suite_run(head, 50, jobs=jobs)

        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(66)

        self.assertIn("windows missing (run 50)", str(caught.exception))

    def test_a_re_run_with_carried_over_green_shards_passes(self):
        head = self.repos.pull_request(72, self.base, {"nsh/src/app.tsx": "app\n"})
        self.add_suite_run(head, 80, attempt=2, jobs=self.second_attempt_jobs(80))

        code, output = self.main("build", "--dry-run", "72")

        self.assertEqual(code, 0)
        self.assertIn(f"#72      {head}  suite 80,{self.github.synthetic_ci[head]}  Change 72", output)

    def test_a_re_run_without_a_carried_over_shard_is_missing(self):
        head = self.repos.pull_request(73, self.base, {"nsh/src/app.tsx": "app\n"})
        jobs = [job for job in self.second_attempt_jobs(81) if job["name"] != "NSH app (Linux, shard 1)"]
        self.add_suite_run(head, 81, attempt=2, jobs=jobs)

        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(73)

        self.assertIn("linux missing (run 81)", str(caught.exception))

    def test_a_failed_blacksmith_watchdog_is_failed_even_while_the_run_waits(self):
        run = {"status": "in_progress", "conclusion": None}
        jobs = [dict(name="Blacksmith runner watchdog", status="completed", conclusion="failure", steps=[])]
        self.assertEqual(ci_batch.classify_suite_run(run, "linux", jobs, {"partial": False, "shard_count": 3}), "failed")
        self.assertEqual(ci_batch.classify_ci_run(run, "windows", jobs, {}), "failed")

    def test_the_blacksmith_windows_workspace_job_name_is_recognized(self):
        jobs = [dict(name="workspace tests (blacksmith-8vcpu-windows-2025)", status="completed", conclusion="success")]
        self.assertIs(ci_batch.ci_system_job(jobs, "windows", "check"), jobs[0])

    def test_a_completed_run_without_the_systems_jobs_is_not_the_systems_newest_run(self):
        head = self.repos.pull_request(68, self.base, {"nsh/src/app.tsx": "app\n"})
        self.add_suite_run(head, 70)
        self.add_suite_run(head, 71, jobs=[])

        code, output = self.main("build", "--dry-run", "68")

        self.assertEqual(code, 0)
        self.assertIn("suite 70", output)
        self.assertNotIn("suite 70,71", output)

    def test_a_newer_running_run_names_the_older_green_one(self):
        head = self.repos.pull_request(67, self.base, {"nsh/src/app.tsx": "app\n"})
        self.add_suite_run(head, 60)
        self.add_suite_run(head, 61, systems=("windows",), status="in_progress", conclusion=None, jobs=[])

        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(67)

        self.assertIn("windows running (run 61, older green run 60)", str(caught.exception))

    def test_ci_test_pr_pushes_the_exact_github_head_and_prints_the_actions_url(self):
        head = self.repos.pull_request(70, self.base, {"x70.txt": "x\n"})

        ci_batch.test_pr(self.git, self.github, 70, say=self.lines.append)

        branch = "test/linux-windows/pr-70"
        self.assertEqual(git(self.repos.origin, "rev-parse", f"refs/heads/{branch}"), head)
        self.assertIn("https://github.com/hexuria/buwiz-forms/actions?query=branch%3Atest%2Flinux-windows%2Fpr-70",
                      "\n".join(self.lines))

    def test_ci_test_pr_refuses_when_the_fetched_sha_is_not_the_github_head(self):
        self.repos.pull_request(71, self.base, {"x71.txt": "x\n"})
        self.github.overrides[71] = {"headRefOid": self.base}

        with self.assertRaisesRegex(ci_batch.BatchError, "not the head GitHub reports"):
            ci_batch.test_pr(self.git, self.github, 71, say=self.lines.append)

        self.assertEqual(git(self.repos.origin, "for-each-ref", "refs/heads/test"), "")

    def test_clean_batch_is_the_tree_the_squash_merges_give(self):
        # #1 edits a.txt in two commits; #2 started before main moved and edits another line of a.txt and adds a
        # file; main moved after both started.
        one = self.repos.pull_request(1, self.base, {"a.txt": "ONE\ntwo\nthree\n"}, {"d.txt": "d\n"})
        two = self.repos.pull_request(2, self.base, {"a.txt": "one\ntwo\nTHREE\n", "c.txt": None})
        self.base = self.repos.advance_main({"b.txt": "b moved\n"})

        branch, sha, record = self.build(1, 2)

        self.assertEqual(branch, "test/linux-windows/batch-1-2")
        self.assertEqual(record.main, self.base)
        self.assertEqual([(p.number, p.head) for p in record.pulls], [(1, one), (2, two)])
        self.assertEqual(record.tree, self.github_squashes(one, two))
        self.assertEqual(git(self.repos.work, "show", f"{sha}:a.txt"), "ONE\ntwo\nTHREE")
        # Pushed: the branch tip is the record commit, one squash per pull request on main, nothing else.
        self.assertEqual(git(self.repos.origin, "rev-parse", f"refs/heads/{branch}"), sha)
        self.assertEqual(git(self.repos.work, "rev-list", "--count", f"{self.base}..{sha}"), "3")
        self.assertEqual(git(self.repos.work, "rev-parse", f"{sha}~3"), self.base)
        self.assertEqual(git(self.repos.work, "rev-parse", f"{sha}~1^{{tree}}"), record.tree)
        message = git(self.repos.work, "log", "-1", "--format=%B", sha)
        self.assertIn(f"Batch-Main: {self.base}", message)
        self.assertIn(f"Batch-PR: 1 {one}\nBatch-PR: 2 {two}", message)
        self.assertIn(f"Batch-Tree: {record.tree}", message)
        # The checkout itself is untouched.
        self.assertEqual(git(self.repos.work, "status", "--porcelain"), "")
        self.assertEqual(git(self.repos.work, "rev-parse", "HEAD"), self.base)

    def test_green_ci_ok_at_the_head_passes_and_is_the_check_the_build_reads(self):
        head = self.repos.pull_request(14, self.base, {"x.txt": "x\n"})

        self.build(14)

        self.assertEqual(self.github.check_run_reads, [head])

    def assert_ci_ok_refused(self, number: int, check_runs: list, state: str):
        head = self.repos.pull_request(number, self.base, {f"n{number}.txt": "x\n"})
        self.github.check_runs_by_sha[head] = [dict(run, head_sha=head) for run in check_runs]

        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(number)

        text = str(caught.exception)
        self.assertIn(f"#{number}", text)
        self.assertIn(head, text)
        expected = ("ci-ok is not reported at this head (a run still going, or none)" if state == "missing"
                    else f"ci-ok is {state}")
        self.assertIn(expected, text)
        self.assertIn("nothing was pushed", text)
        self.assertEqual(git(self.repos.origin, "for-each-ref", "refs/heads/test"), "")

    def test_pending_ci_ok_refuses_and_pushes_nothing(self):
        self.assert_ci_ok_refused(15, [dict(name="ci-ok", status="in_progress", conclusion=None)], "pending")

    def test_failed_ci_ok_refuses_and_pushes_nothing(self):
        self.assert_ci_ok_refused(16, [dict(name="ci-ok", status="completed", conclusion="failure")], "failure")

    def test_cancelled_ci_ok_refuses_and_pushes_nothing(self):
        self.assert_ci_ok_refused(17, [dict(name="ci-ok", status="completed", conclusion="cancelled")], "cancelled")

    def test_skipped_ci_ok_refuses_and_pushes_nothing(self):
        self.assert_ci_ok_refused(18, [dict(name="ci-ok", status="completed", conclusion="skipped")], "skipped")

    def test_missing_ci_ok_refuses_and_pushes_nothing(self):
        self.assert_ci_ok_refused(19, [], "missing")

    def test_green_then_pending_at_one_head_is_refused_as_pending(self):
        self.assert_ci_ok_refused(23, [
            dict(name="ci-ok", status="completed", conclusion="success", id=1,
                 started_at="2026-11-27T10:00:00Z", completed_at="2026-11-27T10:05:00Z"),
            dict(name="ci-ok", status="queued", conclusion=None, id=2, started_at=None, completed_at=None),
        ], "pending")

    def test_red_then_green_at_one_head_passes_even_when_the_timestamps_invert(self):
        head = self.repos.pull_request(24, self.base, {"n24.txt": "x\n"})
        self.github.check_runs_by_sha[head] = [dict(run, head_sha=head) for run in [
            dict(name="ci-ok", status="completed", conclusion="failure", id=1,
                 started_at="2026-11-27T10:10:00Z", completed_at="2026-11-27T10:15:00Z"),
            dict(name="ci-ok", status="completed", conclusion="success", id=2,
                 started_at="2026-11-27T10:00:00Z", completed_at="2026-11-27T10:05:00Z"),
        ]]

        self.build(24)

        pushed = git(self.repos.origin, "for-each-ref", "--format=%(objectname)",
                     "refs/heads/test/linux-windows/batch-24")
        self.assertRegex(pushed, r"^[0-9a-f]{40}$")

    def test_green_then_cancelled_at_one_head_is_refused(self):
        self.assert_ci_ok_refused(25, [
            dict(name="ci-ok", status="completed", conclusion="success", id=1,
                 started_at="2026-11-27T10:00:00Z", completed_at="2026-11-27T10:05:00Z"),
            dict(name="ci-ok", status="completed", conclusion="cancelled", id=2, started_at=None,
                 completed_at="2026-11-27T10:10:00Z"),
        ], "cancelled")

    def test_green_ci_ok_at_an_older_commit_refuses(self):
        old = self.repos.pull_request(20, self.base, {"n20.txt": "old\n"})
        head = self.repos.pull_request(20, old, {"n20.txt": "new\n"})
        self.github.check_runs_by_sha[head] = [dict(name="ci-ok", head_sha=old, status="completed",
                                                    conclusion="success")]

        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(20)

        text = str(caught.exception)
        self.assertIn("#20", text)
        self.assertIn(head, text)
        self.assertIn("ci-ok is not reported at this head (a run still going, or none)", text)
        self.assertIn("nothing was pushed", text)
        self.assertEqual(git(self.repos.origin, "for-each-ref", "refs/heads/test"), "")

    def test_dry_run_prints_the_table_and_pushes_nothing(self):
        head = self.repos.pull_request(21, self.base, {"n21.txt": "x\n"})

        code, output = self.main("build", "--dry-run", "21")

        self.assertEqual(code, 0)
        self.assertEqual(git(self.repos.origin, "for-each-ref", "refs/heads/test"), "")
        self.assertEqual(git(self.repos.work, "for-each-ref", "refs/ci-batch"), "")
        self.assertIn(f"main     {self.base}", output)
        self.assertIn(f"#21      {head}  suite {self.github.synthetic_ci[head]}  Change 21", output)
        self.assertIn("\ntree     ", "\n" + output)
        self.assertIn("dry-run: nothing was pushed", output)
        self.assertNotIn("https://github.com/hexuria/buwiz-forms/actions", output)

    def test_allow_unchecked_lets_one_through_and_prints_the_line(self):
        head = self.repos.pull_request(22, self.base, {"n22.txt": "x\n"})
        self.github.check_runs_by_sha[head] = [dict(name="ci-ok", head_sha=head, status="completed",
                                                    conclusion="failure")]

        code, output = self.main("build", "22", "--allow-unchecked", "22")

        branch = "test/linux-windows/batch-22"
        pushed = git(self.repos.origin, "for-each-ref", "--format=%(objectname)", f"refs/heads/{branch}")
        self.assertEqual(code, 0)
        self.assertRegex(pushed, r"^[0-9a-f]{40}$")
        self.assertIn(f"*** ALLOW-UNCHECKED: #22 at {head}; skipping the ci-ok gate ***", output)

    def test_allow_unchecked_outside_the_batch_warns_and_the_build_goes_on(self):
        self.repos.pull_request(26, self.base, {"n26.txt": "x\n"})

        code, output = self.main("build", "26", "--allow-unchecked", "27")

        branch = "test/linux-windows/batch-26"
        pushed = git(self.repos.origin, "for-each-ref", "--format=%(objectname)", f"refs/heads/{branch}")
        self.assertEqual(code, 0)
        self.assertRegex(pushed, r"^[0-9a-f]{40}$")
        self.assertIn("*** WARNING: --allow-unchecked #27 is not in the batch; the build goes on ***", output)

    def test_order_matters_and_is_kept(self):
        self.repos.pull_request(3, self.base, {"b.txt": "three\n"})
        self.repos.pull_request(4, self.base, {"c.txt": "four\n"})
        branch, _, record = self.build(4, 3, system="linux")
        self.assertEqual(branch, "test/linux/batch-4-3")
        self.assertEqual(record.numbers(), [4, 3])

    def test_conflict_names_the_pull_request_and_files_and_pushes_nothing(self):
        self.repos.pull_request(5, self.base, {"a.txt": "five\ntwo\nthree\n"})
        self.repos.pull_request(6, self.base, {"a.txt": "six\ntwo\nthree\n", "b.txt": "six\n"})
        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(5, 6)
        text = str(caught.exception)
        self.assertIn("#6 conflicts with main plus #5", text)
        self.assertIn("a.txt", text)
        self.assertNotIn("b.txt", text)
        self.assertEqual(git(self.repos.origin, "for-each-ref", "refs/heads/test"), "")

    def test_refuses_a_pull_request_not_on_main_a_draft_or_a_closed_one_and_says_which(self):
        for number in (7, 8, 9, 10, 11):
            self.repos.pull_request(number, self.base, {f"n{number}.txt": "x\n"})
        self.github.overrides = {8: {"baseRefName": "feat/other"}, 9: {"isDraft": True}, 10: {"state": "CLOSED"},
                                 11: {"state": "MERGED"}}
        with self.assertRaises(ci_batch.BatchError) as caught:
            self.build(7, 8, 9, 10, 11)
        text = str(caught.exception)
        self.assertNotIn("#7", text)
        self.assertIn("#8 is based on 'feat/other', not main", text)
        self.assertIn("#9 is a draft", text)
        self.assertIn("#10 is closed", text)
        self.assertIn("#11 is merged", text)
        self.assertEqual(git(self.repos.origin, "for-each-ref", "refs/heads/test"), "")

    def test_refuses_a_head_that_is_not_a_full_sha(self):
        self.repos.pull_request(12, self.base, {"x.txt": "x\n"})
        self.github.overrides = {12: {"headRefOid": self.github.sha("refs/pull/12/head")[:12]}}
        with self.assertRaisesRegex(ci_batch.BatchError, "no full head sha"):
            self.build(12)

    def test_refuses_when_github_and_the_remote_disagree(self):
        self.repos.pull_request(13, self.base, {"x.txt": "x\n"})
        self.github.overrides = {13: {"headRefOid": self.base}}
        with self.assertRaisesRegex(ci_batch.BatchError, "moved while reading"):
            self.build(13)

    def test_arguments(self):
        self.assertEqual(ci_batch.parse_build_args(["12", "#34"]), ("linux-windows", [12, 34], False, [], []))
        self.assertEqual(ci_batch.parse_build_args(["all", "12"]), ("all", [12], False, [], []))
        self.assertEqual(ci_batch.parse_build_args(["--dry-run", "all", "12", "34", "--allow-unchecked", "12",
                                                    "--allow-unchecked", "#34", "--allow-unsuited", "12",
                                                    "--allow-unsuited=#34"]),
                         ("all", [12, 34], True, [12, 34], [12, 34]))
        for bad in ([], ["linux"], ["12", "12"], ["mac", "12"], ["12", "x"], ["12", "--allow-unchecked"],
                    ["12", "--allow-unchecked", "x"], ["12", "--allow-unsuited"],
                    ["12", "--allow-unsuited", "x"], ["12", "--allow-unsuited="], ["12", "--what"]):
            with self.subTest(bad=bad), self.assertRaises(ci_batch.BatchError):
                ci_batch.parse_build_args(bad)

    def test_record_round_trips(self):
        record = ci_batch.Record("a" * 40, [ci_batch.Pull(1, "b" * 40), ci_batch.Pull(22, "c" * 40)], "d" * 40,
                                 "linux-windows", allow_unsuited=[22])
        self.assertIn(f"Batch-Allow-Unsuited: 22 {'c' * 40}", ci_batch.format_record(record))
        self.assertEqual(ci_batch.parse_record(ci_batch.format_record(record)), record)
        with self.assertRaises(ci_batch.BatchError):
            ci_batch.parse_record("just a commit\n")


class AfterTheBuildTests(BatchTestCase):
    def setUp(self):
        super().setUp()
        self.repos.pull_request(1, self.base, {"a.txt": "ONE\ntwo\nthree\n"})
        self.repos.pull_request(2, self.base, {"b.txt": "two\n"})
        self.repos.pull_request(3, self.base, {"c.txt": "three\n"})
        self.branch, self.sha, self.record = self.build(1, 2, 3)

    def runs(self, ci="success", nsh="success", status="completed", sha=None):
        sha = sha or self.sha
        self.github.run_list = [
            dict(databaseId=1, workflowName="CI", workflowFile=".github/workflows/ci.yml", status=status,
                 conclusion=ci if status == "completed" else "", headSha=sha, url="u1", event="push",
                 createdAt="2026-11-26T10:00:00Z"),
            dict(databaseId=2, workflowName="NSH app", workflowFile=".github/workflows/nsh.yml", status="completed",
                 conclusion=nsh, headSha=sha, url="u2", event="push", createdAt="2026-11-26T10:00:00Z"),
        ]

    def status(self) -> str:
        return ci_batch.status(self.git, self.github, self.branch, say=self.lines.append)

    def merge(self):
        return ci_batch.merge_commands(self.git, self.github, self.branch, say=self.lines.append)

    def test_status_green_running_and_red_with_the_failed_job_and_a_bisect(self):
        self.assertEqual(self.status(), "running")  # no runs yet
        self.runs(status="in_progress")
        self.assertEqual(self.status(), "running")
        self.runs()
        self.assertEqual(self.status(), "green")
        self.runs(sha="f" * 40)  # runs of an older push to the branch do not count
        self.assertEqual(self.status(), "running")
        self.runs(nsh="failure")
        self.github.job_lists = {2: [dict(name="screens (linux, 1)", conclusion="failure", url="j"),
                                     dict(name="build (linux)", conclusion="success", url="k")]}
        self.lines.clear()
        self.assertEqual(self.status(), "red")
        text = "\n".join(self.lines)
        self.assertIn("failed job: screens (linux, 1)", text)
        self.assertNotIn("build (linux)", text)
        self.assertIn("does not say which pull request", text)
        self.assertIn("just ci-batch linux-windows 1 2\n", text + "\n")
        self.assertIn("just ci-batch linux-windows 3\n", text + "\n")

    def test_status_matches_the_workflow_file_not_the_display_name(self):
        self.runs()
        for run in self.github.run_list:
            run["workflowName"] = "Renamed"

        self.assertEqual(self.status(), "green")

    def test_merge_prints_the_commands_in_order_with_the_recorded_heads(self):
        self.runs()
        commands = self.merge()
        self.assertEqual(commands, [
            f"gh pr merge {p.number} --repo hexuria/buwiz-forms --squash --match-head-commit {p.head}"
            f" --subject 'Change {p.number} (#{p.number})' --body 'Body for change {p.number}'"
            for p in self.record.pulls])
        self.assertEqual([c.split()[3] for c in commands], ["1", "2", "3"])

    def test_merge_refuses_a_pull_title_with_a_local_path(self):
        self.runs()
        self.github.overrides = {1: {"title": "built in /Users/" + "alice/project"}}
        with self.assertRaisesRegex(ci_batch.BatchError, "absolute local path"):
            self.merge()

    def test_merge_refuses_a_pull_body_with_a_local_path(self):
        self.runs()
        self.github.overrides = {1: {"body": "built in /Users/" + "alice/project"}}
        with self.assertRaisesRegex(ci_batch.BatchError, "absolute local path"):
            self.merge()

    def test_merge_refuses_unless_green(self):
        self.runs(ci="failure")
        with self.assertRaisesRegex(ci_batch.BatchError, "is red, not green"):
            self.merge()

    def test_merge_refuses_when_main_moved(self):
        self.runs()
        self.repos.advance_main({"e.txt": "e\n"})
        with self.assertRaisesRegex(ci_batch.BatchError, "main moved"):
            self.merge()

    def test_merge_refuses_when_a_head_moved_or_the_pull_request_changed(self):
        self.runs()
        self.repos.pull_request(2, self.base, {"b.txt": "two again\n"})
        with self.assertRaisesRegex(ci_batch.BatchError, "#2 moved"):
            self.merge()
        self.repos.pull_request(2, self.record.pulls[1].head)
        self.github.overrides = {3: {"isDraft": True}}
        with self.assertRaisesRegex(ci_batch.BatchError, "#3 is a draft"):
            self.merge()

    def test_the_record_survives_its_branch_being_deleted(self):
        git(self.repos.origin, "update-ref", "-d", f"refs/heads/{self.branch}")
        self.runs()
        self.assertEqual(len(self.merge()), 3)

    def test_verify_equal_after_the_squash_merges_and_unequal_otherwise(self):
        say = self.lines.append
        self.assertFalse(ci_batch.verify(self.git, self.github, self.branch, say=say))
        self.assertIn("does not cover main", "\n".join(self.lines))
        # The owner merges the three in order; main is then the batch's tree.
        git(self.repos.work, "checkout", "-q", "main")
        for pull in self.record.pulls:
            git(self.repos.work, "merge", "-q", "--squash", pull.head)
            git(self.repos.work, "commit", "-q", "-m", f"#{pull.number}")
        git(self.repos.work, "push", "-q", "origin", "main")
        self.lines.clear()
        self.assertTrue(ci_batch.verify(self.git, self.github, self.branch, say=say))
        self.assertTrue(self.lines[0].startswith("equal: "))
        # Something else merged on top: not covered.
        self.repos.advance_main({"z.txt": "z\n"})
        self.assertFalse(ci_batch.verify(self.git, self.github, self.branch, say=say))


class JustfileTests(unittest.TestCase):
    def test_ci_suite_recipe_recreates_the_label_and_prints_the_checks_link(self):
        justfile = (ROOT / "justfile").read_text(encoding="utf-8")
        recipe = re.search(r"(?ms)^ci-suite number system=\"\":\n(.*?)(?=^\S|\Z)", justfile)
        self.assertIsNotNone(recipe)
        text = recipe.group(0)
        self.assertIn('label="ci:suite$suffix"', text)
        self.assertIn('gh label create "$label" --repo hexuria/buwiz-forms --force', text)
        self.assertIn('gh pr edit "$number" --repo hexuria/buwiz-forms --remove-label "$label"', text)
        self.assertIn('gh pr edit "$number" --repo hexuria/buwiz-forms --add-label "$label"', text)
        self.assertIn('https://github.com/hexuria/buwiz-forms/pull/$number/checks', text)

    def test_recipes_call_the_script(self):
        justfile = (ROOT / "justfile").read_text(encoding="utf-8")
        for recipe, command in (("ci-batch *args", "build"), ("ci-batch-status branch", "status"),
                                ("ci-batch-merge branch", "merge"), ("ci-batch-verify branch", "verify"),
                                ("ci-test-pr number system=\"\"", "test-pr")):
            with self.subTest(recipe=recipe):
                self.assertIn(f"\n{recipe}:\n    {{{{PYTHON}}}} scripts/ci_batch.py {command} ", justfile)


class BatchDocsTests(unittest.TestCase):
    def test_the_batch_docs_list_both_gates_and_both_escape_hatches(self):
        docs = (ROOT / "docs/CI.md").read_text(encoding="utf-8")
        self.assertIn("## Asking for the suites on a pull request", docs)
        for wording in ("ci:suite-linux", "ci:suite-windows", "ci:suite-macos", "ci:suite-all", "just ci-suite",
                        "a new push needs a new ask", "exact head"):
            self.assertIn(wording, docs)
        self.assertIn("### What a pull request needs before a batch", docs)
        section = docs.split("### What a pull request needs before a batch", 1)[1].split("\n## ", 1)[0]
        for wording in ("ci-ok", "every pull request", "ci.yml's tests-ok", "pull_request suite run",
                        "test-lane push", "judged per needed system", "nsh.yml", "just ci-suite",
                        "--allow-unchecked", "--allow-unsuited", "every shard"):
            self.assertIn(wording, section)


if __name__ == "__main__":
    unittest.main()
