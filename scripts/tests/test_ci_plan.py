"""scripts/ci_plan.py (what each CI run does), the workflows that run it, and the screen-test shard script."""

from __future__ import annotations

import ast
import importlib.util
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CI = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
NSH = (ROOT / ".github/workflows/nsh.yml").read_text(encoding="utf-8")
POPPLER_ACTION = (ROOT / ".github/actions/poppler/action.yml").read_text(encoding="utf-8")

spec = importlib.util.spec_from_file_location("ci_plan", ROOT / "scripts/ci_plan.py")
ci_plan = importlib.util.module_from_spec(spec)
assert spec.loader is not None
spec.loader.exec_module(ci_plan)

shard_spec = importlib.util.spec_from_file_location("nsh_screen_shards", ROOT / "scripts/nsh_screen_shards.py")
nsh_screen_shards = importlib.util.module_from_spec(shard_spec)
assert shard_spec.loader is not None
shard_spec.loader.exec_module(nsh_screen_shards)


def job(workflow: str, name: str) -> str:
    match = re.search(rf"(?ms)^  {re.escape(name)}:\n(.*?)(?=^  [a-z][a-z0-9-]*:\n|\Z)", workflow)
    if match is None:
        raise AssertionError(f"missing job {name}")
    return match.group(0)


def yaml_indent(line: str) -> int:
    return len(line) - len(line.lstrip(" "))


def workflow_step(lines: list[str], use_index: int) -> str:
    """The YAML step containing one `uses` line, without depending on a YAML parser."""
    use_indent = yaml_indent(lines[use_index])
    start = use_index
    if not lines[use_index].lstrip().startswith("- "):
        for index in range(use_index - 1, max(-1, use_index - 15), -1):
            line = lines[index]
            if line.lstrip().startswith("- ") and yaml_indent(line) < use_indent:
                start = index
                break
    start_indent = yaml_indent(lines[start])
    end = len(lines)
    for index in range(start + 1, len(lines)):
        line = lines[index]
        if not line.strip():
            continue
        line_indent = yaml_indent(line)
        if line_indent < start_indent or (line_indent == start_indent and line.lstrip().startswith("- ")):
            end = index
            break
    return "\n".join(lines[start:end])


def workflow_job(lines: list[str], use_index: int) -> str:
    """The workflow job containing one line."""
    start = 0
    job_name = re.compile(r"^  [a-z][a-z0-9-]*:\s*$")
    for index in range(use_index, -1, -1):
        if job_name.match(lines[index]):
            start = index
            break
    end = len(lines)
    for index in range(start + 1, len(lines)):
        if job_name.match(lines[index]):
            end = index
            break
    return "\n".join(lines[start:end])


def static_path_strings(node: ast.AST, env: dict[str, set[str]]) -> set[str]:
    """The literal path pieces in a simple Path expression, with loop variables and constants resolved."""
    if isinstance(node, ast.Constant) and isinstance(node.value, str):
        return {node.value}
    if isinstance(node, ast.Name):
        return set(env.get(node.id, set()))
    if isinstance(node, ast.Attribute):
        return static_path_strings(node.value, env)
    if isinstance(node, ast.BinOp) and isinstance(node.op, ast.Div):
        left = static_path_strings(node.left, env)
        right = static_path_strings(node.right, env)
        if left and right:
            return {f"{head.rstrip('/')}/{tail.lstrip('/')}" for head in left for tail in right}
        return left or right
    if isinstance(node, (ast.Tuple, ast.List)):
        return {value for item in node.elts for value in static_path_strings(item, env)}
    return set()


class DocsReadVisitor(ast.NodeVisitor):
    """Find straightforward reads of docs/ paths in a Python source file."""

    def __init__(self) -> None:
        self.env: dict[str, set[str]] = {}
        self.reads: set[str] = set()

    def visit_Assign(self, node: ast.Assign) -> None:
        values = static_path_strings(node.value, self.env)
        if values:
            for target in node.targets:
                if isinstance(target, ast.Name):
                    self.env[target.id] = values
        self.generic_visit(node)

    def visit_For(self, node: ast.For) -> None:
        self.visit(node.iter)
        values = static_path_strings(node.iter, self.env)
        saved = dict(self.env)
        if isinstance(node.target, ast.Name) and values:
            self.env[node.target.id] = values
        for child in node.body:
            self.visit(child)
        self.env = saved
        for child in node.orelse:
            self.visit(child)

    @staticmethod
    def write_mode(node: ast.Call) -> bool:
        mode = ""
        if len(node.args) > 1 and isinstance(node.args[1], ast.Constant) and isinstance(node.args[1].value, str):
            mode = node.args[1].value
        for keyword in node.keywords:
            if keyword.arg == "mode" and isinstance(keyword.value, ast.Constant) and isinstance(keyword.value.value, str):
                mode = keyword.value.value
        return mode[:1] in {"w", "x", "a"}

    def visit_Call(self, node: ast.Call) -> None:
        reading = isinstance(node.func, ast.Attribute) and node.func.attr in {"read_text", "read_bytes", "open"}
        reading = reading or isinstance(node.func, ast.Name) and node.func.id == "open"
        if reading and not self.write_mode(node):
            values = set()
            if isinstance(node.func, ast.Attribute):
                values |= static_path_strings(node.func.value, self.env)
            for argument in node.args:
                values |= static_path_strings(argument, self.env)
            self.reads.update(value for value in values if value.startswith("docs/"))
        self.generic_visit(node)


def docs_reads(path: Path) -> set[str]:
    visitor = DocsReadVisitor()
    visitor.visit(ast.parse(path.read_text(encoding="utf-8")))
    return visitor.reads


def pr(*changed: str, **kw):
    return ci_plan.decide(event="pull_request", ref="refs/pull/1/merge", changed=list(changed), **kw)


def push_to(branch: str, *changed: str):
    return ci_plan.decide(event="push", ref=f"refs/heads/{branch}", branch=branch, changed=list(changed))


def manual(ref: str = "refs/heads/feat/x", **inputs):
    return ci_plan.decide(event="workflow_dispatch", ref=ref, **inputs)


# The condition ci.yml's entry jobs carry: a closed or draft pull request takes no runner, except that a labeled
# event reaches the planner (a ci:suite* label is a draft's explicit request; any other label plans nothing there).
NOT_CLOSED_OR_DRAFT = ("(github.event_name != 'pull_request' || (github.event.pull_request.state != 'closed' "
                       "&& github.event.action != 'closed' && (!github.event.pull_request.draft || "
                       "github.event.action == 'labeled')))")

NOTHING_HEAVY = dict(check_tests=False, installer=False, screens=False, build=False, nsh_rust=False, core_plain=False,
                     nsh_systems=[], nsh_agent_check=False)

NON_SUITE_LABEL = ("github.event_name == 'pull_request' && github.event.action == 'labeled' "
                   "&& github.event.label.name != 'ci:suite' && github.event.label.name != 'ci:suite-linux' "
                   "&& github.event.label.name != 'ci:suite-windows' && github.event.label.name != 'ci:suite-macos' "
                   "&& github.event.label.name != 'ci:suite-all' && github.event.label.name != 'ci:ok'")
SUITE_LABEL = ("github.event_name == 'pull_request' && github.event.action == 'labeled' "
               "&& (github.event.label.name == 'ci:suite' || github.event.label.name == 'ci:suite-linux' "
               "|| github.event.label.name == 'ci:suite-windows' || github.event.label.name == 'ci:suite-macos' "
               "|| github.event.label.name == 'ci:suite-all')")
DRAFT_NOT_READY = ("github.event_name == 'pull_request' && github.event.pull_request.draft "
                   "&& github.event.action != 'labeled'")
CLOSED_PULL_REQUEST = "github.event_name == 'pull_request' && github.event.action == 'closed'"
CI_OK_LANE_NONE = "needs.changes.outputs.lane == 'none' && 'label-ignored' || "
CI_OK_CLOSED = CLOSED_PULL_REQUEST + " && 'closed' || "
CI_OK_NAME = ("    name: ${{ " + CI_OK_LANE_NONE + CI_OK_CLOSED + "(" + NON_SUITE_LABEL + ") && 'label-ignored' || ("
              + DRAFT_NOT_READY + ") && 'not-ready' || "
              "((github.event_name == 'pull_request' || (github.event_name == 'push' && "
              "!startsWith(github.ref, 'refs/heads/test/'))) && 'ci-ok' || 'tests-ok') }}\n")
CI_TESTS_OK_LANE = "needs.changes.outputs.lane != 'suite' && 'tests-not-requested' || "
NSH_TESTS_OK_LANE = "needs.plan.outputs.lane != 'suite' && 'tests-not-requested' || "
CI_TESTS_OK_NAME = "    name: ${{ " + CI_TESTS_OK_LANE + "(" + SUITE_LABEL + ") && 'tests-ok' || 'tests-not-requested' }}\n"
NSH_TESTS_OK_NAME = "    name: ${{ " + NSH_TESTS_OK_LANE + "(" + SUITE_LABEL + ") && 'tests-ok' || 'tests-not-requested' }}\n"


class AgentGatePolicyTests(unittest.TestCase):
    def test_every_agent_gated_nsh_rust_file_is_an_agent_compile_input(self):
        missing = []
        for base in ("nsh/src", "nsh/tests"):
            for path in sorted((ROOT / base).rglob("*.rs")):
                if 'feature = "agent"' not in path.read_text(encoding="utf-8"):
                    continue
                relative = path.relative_to(ROOT).as_posix()
                if not ci_plan.NSH_AGENT_CHECK_INPUTS.match(relative):
                    missing.append(relative)
        self.assertEqual(missing, [])


class ScriptDocsPolicyTests(unittest.TestCase):
    def test_script_tests_read_exactly_the_docs_files_on_the_planner_list(self):
        found = set()
        for path in sorted((ROOT / "scripts/tests").glob("test_*.py")):
            found.update(docs_reads(path))
        expected = {path for path in ci_plan.SCRIPT_INPUT_DOCS if not path.endswith("/")}
        self.assertEqual(found, expected)

    def test_every_docs_path_a_script_reads_is_on_the_same_planner_list(self):
        uncovered = {}
        for path in sorted((ROOT / "scripts").rglob("*.py")):
            if "tests" in path.relative_to(ROOT / "scripts").parts:
                continue
            reads = {read for read in docs_reads(path) if not ci_plan.script_input_doc(read)}
            if reads:
                uncovered[path.relative_to(ROOT).as_posix()] = sorted(reads)
        self.assertEqual(uncovered, {})

    def test_docs_files_scripts_read_are_script_inputs_not_plain_docs(self):
        examples = [item if not item.endswith("/") else item + "1601C/findings.json" for item in ci_plan.SCRIPT_INPUT_DOCS]
        self.assertGreater(len(examples), 0)
        for path in examples:
            with self.subTest(path=path):
                self.assertEqual(ci_plan.classify(path), "scripts")
                plan = pr(path)
                self.assertEqual(plan["lane"], "quick")
                self.assertEqual(plan["check_systems"], [])
                self.assertFalse(plan["nsh_check"])
                self.assertTrue(plan["scripts"])
                self.assertFalse(plan["docs_only"])
                self.assertFalse(plan["legacy_in_changes"])
                self.assertTrue(plan["legacy_guard"])


class QuickLaneTests(unittest.TestCase):
    def assert_quick(self, plan, *, check: bool, nsh_check: bool, scripts: bool = False, validation: bool = False,
                     nsh_agent_check: bool = False):
        self.assertEqual(plan["lane"], "quick")
        self.assertEqual(plan["check_systems"], ["linux"] if check else [])
        self.assertEqual(plan["nsh_check"], nsh_check)
        self.assertEqual(plan["nsh_agent_check"], nsh_agent_check)
        self.assertEqual(plan["scripts"], scripts)
        self.assertEqual(plan["validation_systems"], ["linux"] if validation else [])
        for name, value in NOTHING_HEAVY.items():
            if name != "nsh_agent_check":
                self.assertEqual(plan[name], value, name)

    def test_docs_only_runs_only_the_cheapest_jobs(self):
        plan = pr("docs/plans/x.md", "README.md", "CONTRIBUTING.md", "docs/agent.md", "nsh/AGENTS.md",
                  "assets/brand/buwiz-forms.svg", "assets/badges/forms.svg", ".github/PULL_REQUEST.md")
        self.assert_quick(plan, check=False, nsh_check=False)
        self.assertTrue(plan["docs_only"])
        self.assertTrue(plan["legacy_in_changes"])
        self.assertFalse(plan["legacy_guard"])
        out = ci_plan.outputs(plan)
        self.assertEqual((out["docs_only"], out["legacy_in_changes"], out["legacy_guard"]), ("true", "true", "false"))

    def test_docs_plus_one_non_docs_file_plans_as_today(self):
        plan = pr("docs/x.md", "crates/bir-core/src/lib.rs")
        self.assert_quick(plan, check=True, nsh_check=True)
        self.assertFalse(plan["docs_only"])
        self.assertFalse(plan["legacy_in_changes"])
        self.assertTrue(plan["legacy_guard"])
        self.assertEqual(ci_plan.outputs(plan)["legacy_guard"], "true")

    def test_the_readme_and_its_pictures_are_docs(self):
        # #494: README.md with assets/readme/showcase.png ran every quick check as app code.
        self.assert_quick(pr("README.md", "assets/readme/showcase.png", "assets/readme/showcase/README.md",
                             "assets/readme/showcase/iphone.jpg"), check=False, nsh_check=False)
        self.assertEqual(ci_plan.classify("assets/readme/showcase/iphone.jpg"), "docs")

    def test_app_change_runs_the_quick_checks_on_linux(self):
        self.assert_quick(pr("crates/bir-cli/src/main.rs"), check=True, nsh_check=False)

    def test_a_crate_the_app_is_built_on_also_runs_the_nsh_type_check(self):
        for path in ("crates/bir-core/src/lib.rs", "crates/bir-app-api/src/lib.rs",
                     "crates/bir-sheet/src/lib.rs", "sheets/2551q-2018.sheet.json",
                     "Cargo.lock", "forms/1601C.json",
                     "justfile", "nsh/src/print.rs", "nsh/Cargo.toml"):
            with self.subTest(path=path):
                self.assert_quick(pr(path), check=True, nsh_check=True, nsh_agent_check=(path == "nsh/Cargo.toml"))
                self.assertTrue(ci_plan.what_changed([path])["nsh"], path)

    def test_nsh_ui_and_screen_tests_run_the_nsh_type_check_and_the_script_tests(self):
        # scripts/tests/test_typed_text_stays.py reads the screens' sources.
        for path in ("nsh/screens/home/Home.tsx", "nsh/screens/home/Home.test.tsx", "nsh/tests/agent.rs"):
            with self.subTest(path=path):
                self.assert_quick(pr(path), check=False, nsh_check=True, scripts=True,
                                  nsh_agent_check=(path == "nsh/tests/agent.rs"))

    def test_installer_and_packaging_run_only_the_script_tests(self):
        for path in ("packaging/windows/nsh.wxs", "assets/windows/x.png", "scripts/package_msix.ps1", "scripts/smoke_windows_release.ps1",
                     "packaging/linux/build-packages.sh", "assets/macos/x.png", "entitlements.plist",
                     ".github/workflows/release.yml", "scripts/setup-linux.sh", "scripts/tests/test_ci_plan.py"):
            with self.subTest(path=path):
                self.assert_quick(pr(path), check=False, nsh_check=False, scripts=True)

    def test_script_input_paths_run_the_script_tests_on_windows_for_pull_requests(self):
        plan = pr("docs/x.md")
        self.assertIn("scripts_windows", plan)
        self.assertFalse(plan["scripts_windows"])
        self.assertEqual(ci_plan.outputs(plan).get("scripts_windows"), "false")
        for path in ("scripts/ci_plan.py", "scripts/tests/test_ci_plan.py", "scripts/ci/apt_update.sh",
                     ".githooks/pre-push", ".github/workflows/ci.yml", ".github/workflows/release.yml", "justfile"):
            with self.subTest(path=path):
                plan = pr(path)
                self.assertTrue(plan.get("scripts_windows"), path)
                self.assertEqual(ci_plan.outputs(plan).get("scripts_windows"), "true")
        for path in ("scripts", "scripts2/x.py", ".githooksx/pre-push", ".github/workflowsx/ci.yml",
                     "nested/justfile", "docs/x.md"):
            with self.subTest(path=path):
                self.assertFalse(pr(path).get("scripts_windows"), path)

    def test_the_windows_script_tests_are_a_pull_request_check_only(self):
        self.assertFalse(push_to("main", "scripts/ci_plan.py").get("scripts_windows"))
        self.assertFalse(push_to("codex/x", "scripts/ci_plan.py").get("scripts_windows"))
        self.assertFalse(push_to("test/windows/x", "scripts/ci_plan.py").get("scripts_windows"))
        self.assertFalse(ci_plan.decide(event="schedule", ref="refs/heads/main").get("scripts_windows"))
        self.assertFalse(manual().get("scripts_windows"))
        self.assertTrue(pr("scripts/ci_plan.py", action="labeled", label="ci:suite-windows").get("scripts_windows"))

    def test_nsh_manifest_and_workflow_run_the_script_tests_and_the_type_check(self):
        for path in ("nsh/nsh.json", ".github/workflows/nsh.yml"):
            with self.subTest(path=path):
                self.assert_quick(pr(path), check=False, nsh_check=True, scripts=True)

    def test_look_alike_and_retired_paths_are_app_code(self):
        for path in ("installer.iss", "installer.iss.bak", "assets/windowsfoo/x.png", "packaging/linux2/x.sh",
                     "scripts/tests_helper.py", "scripts/setup-linux.sh.orig", ".github/workflows/cirelease.yml",
                     "crates/bir-shell/src/host.rs", "app/main.js", "assets/linux/dev.goldcoders.bir.desktop",
                     "scripts/linux_candidate_certification.md", "crates/bir-core/README.md", "assets/brandx/a.svg",
                     "assets/readmes/a.png", "assets/readme.png"):
            with self.subTest(path=path):
                self.assertEqual(pr(path)["check_systems"], ["linux"])

    def test_validation_audits_run_on_linux_only_for_their_paths(self):
        for path in ("rules/forms/x/gaps.md", "crates/bir-rules-codegen/src/lib.rs", ".github/workflows/ci.yml",
                     "scripts/ci_plan.py", "rust-toolchain.toml"):
            with self.subTest(path=path):
                self.assert_quick(pr(path), check=True, nsh_check=ci_plan.NSH_CHECK_INPUTS.match(path) is not None,
                                  validation=True)

    def test_validation_label_and_ebirforms_branch_run_them_on_linux(self):
        self.assert_quick(pr("docs/x.md", labels=("run-validation",)), check=False, nsh_check=False, validation=True)
        self.assert_quick(pr("docs/x.md", branch="ebirforms-sync"), check=False, nsh_check=False, validation=True)

    def test_the_validation_label_matches_case_insensitively_like_github_expressions(self):
        for label in ("Run-Validation", "RUN-VALIDATION", "run-validatıon"):
            with self.subTest(label=label):
                self.assert_quick(pr("docs/x.md", labels=(label,)), check=False, nsh_check=False, validation=True)
        self.assert_quick(pr("docs/x.md", labels=("run-validation-extra",)), check=False, nsh_check=False)

    def test_unknown_range_runs_every_quick_check_but_not_the_audits(self):
        for changed in (None, []):
            with self.subTest(changed=changed):
                plan = ci_plan.decide(event="pull_request", ref="refs/pull/1/merge", changed=changed)
                self.assert_quick(plan, check=True, nsh_check=True, nsh_agent_check=True)
                self.assertTrue(plan.get("scripts_windows"))

    def test_agent_compile_check_follows_the_plug_pin_and_agent_only_files(self):
        for path in ("nsh/Cargo.toml", "nsh/Cargo.lock", "nsh/src/agent.rs", "nsh/tests/agent.rs",
                     "nsh/tests/agent_send.rs", "nsh/tests/window_plane.rs"):
            with self.subTest(path=path):
                self.assertTrue(pr(path)["nsh_agent_check"])
        for path in ("nsh/screens/home/Home.tsx", "nsh/tests/other.rs", "crates/bir-core/src/lib.rs"):
            with self.subTest(path=path):
                self.assertFalse(pr(path)["nsh_agent_check"])

    def test_agent_compile_check_is_a_pull_request_check_only(self):
        self.assertFalse(push_to("main", "nsh/Cargo.lock")["nsh_agent_check"])
        self.assertFalse(ci_plan.decide(event="schedule", ref="refs/heads/main")["nsh_agent_check"])

    def test_push_to_main_and_codex_run_the_quick_lane(self):
        for ref in ("refs/heads/main", "refs/heads/codex/x"):
            with self.subTest(ref=ref):
                plan = ci_plan.decide(event="push", ref=ref, changed=["crates/bir-core/src/lib.rs"])
                self.assert_quick(plan, check=True, nsh_check=True)
                self.assert_quick(ci_plan.decide(event="push", ref=ref, changed=["docs/x.md"]),
                                  check=False, nsh_check=False)


class ClosedAndDraftTests(unittest.TestCase):
    EVERYTHING = ("crates/bir-core/src/lib.rs", "rules/x.json", "nsh/screens/x.tsx", "packaging/windows/x",
                  "scripts/tests/test_ci_plan.py")

    def assert_nothing(self, plan):
        self.assertEqual(plan["lane"], "none")
        out = ci_plan.outputs(plan)
        for name in ("check", "nsh_check", "nsh_agent_check", "scripts", "scripts_windows", "installer", "validation",
                     "nsh_macos", "nsh_linux", "nsh_windows", "screens", "build", "nsh_rust", "core_plain", "linux_packages",
                     "docs_only", "legacy_in_changes", "legacy_guard"):
            self.assertEqual(out[name], "false", name)
        self.assertEqual(json.loads(out["check_matrix"]), {"include": []})
        self.assertEqual(json.loads(out["validation_matrix"]), [])

    def test_a_closed_pull_request_plans_nothing(self):
        for draft in (False, True):
            with self.subTest(draft=draft):
                self.assert_nothing(pr(*self.EVERYTHING, action="closed", draft=draft, branch="ebirforms-sync",
                                       labels=("run-validation",)))
        self.assert_nothing(ci_plan.decide(event="pull_request", ref="refs/heads/main", action="closed", changed=None))

    def test_a_draft_plans_nothing(self):
        for action in ("opened", "synchronize", "reopened"):
            with self.subTest(action=action):
                self.assert_nothing(pr(*self.EVERYTHING, action=action, draft=True, labels=("run-validation",)))

    def test_ready_for_review_and_a_push_to_a_ready_pull_request_run_the_quick_lane(self):
        for action in ("ready_for_review", "opened", "synchronize", "reopened"):
            with self.subTest(action=action):
                plan = pr("crates/bir-core/src/lib.rs", action=action, draft=False)
                self.assertEqual(plan["lane"], "quick")
                self.assertEqual((plan["check_systems"], plan["nsh_check"]), (["linux"], True))

    def test_only_pull_requests_have_drafts(self):
        self.assertEqual(ci_plan.decide(event="push", ref="refs/heads/main", action="closed", draft=True,
                                        changed=["crates/bir-core/src/lib.rs"])["lane"], "quick")

    def test_main_reads_the_action_and_the_draft_flag(self):
        with tempfile.TemporaryDirectory() as temp:
            out = Path(temp) / "out"
            base = {**os.environ, "EVENT": "pull_request", "REF": "refs/pull/1/merge", "PR_NUMBER": "",
                    "PR_BASE": "", "PR_HEAD": "", "GITHUB_OUTPUT": str(out), "GITHUB_STEP_SUMMARY": ""}
            for extra, lane in ((dict(ACTION="closed", DRAFT="false"), "none"),
                                (dict(ACTION="synchronize", DRAFT="true"), "none"),
                                (dict(ACTION="ready_for_review", DRAFT="false"), "quick")):
                with self.subTest(**extra):
                    out.write_text("")
                    result = subprocess.run([sys.executable, "-I", str(ROOT / "scripts/ci_plan.py")],
                                            env={**base, **extra}, capture_output=True, text=True, check=False)
                    self.assertEqual(result.returncode, 0, result.stderr)
                    values = dict(line.split("=", 1) for line in out.read_text().splitlines())
                    self.assertEqual(values["lane"], lane)


class SuiteLabelTests(unittest.TestCase):
    def labeled(self, label: str, *changed: str, **kw):
        return pr(*changed, action="labeled", label=label, **kw)

    def assert_nothing(self, plan):
        self.assertEqual(plan["lane"], "none")
        self.assertEqual((plan["check_systems"], plan["nsh_systems"], plan["validation_systems"]), ([], [], []))
        self.assertFalse(plan["check_tests"] or plan["nsh_check"] or plan["scripts"] or plan["installer"]
                         or plan["screens"] or plan["build"] or plan["nsh_rust"] or plan["core_plain"])

    def test_ci_suite_plans_the_quick_checks_and_the_linux_and_windows_suites(self):
        plan = self.labeled("ci:suite", "crates/bir-core/src/lib.rs")

        self.assertEqual(plan["lane"], "suite")
        self.assertEqual(plan["check_systems"], ["linux", "windows"])
        self.assertTrue(plan["check_tests"])
        self.assertEqual(plan["nsh_systems"], ["linux", "windows"])
        self.assertTrue(plan["nsh_check"])
        self.assertTrue(plan["screens"] and plan["build"] and plan["nsh_rust"] and plan["core_plain"])
        out = ci_plan.outputs(plan)
        self.assertEqual(out["chosen_systems"], "linux,windows")
        self.assertEqual(json.loads(out["check_matrix"])["include"], [
            {"os": "ubuntu-22.04", "target": "x86_64-unknown-linux-gnu", "tests": True},
            {"os": "windows-latest", "target": "x86_64-pc-windows-msvc", "tests": True},
        ])

    def test_one_system_and_all_system_labels_pick_their_systems(self):
        windows = self.labeled("ci:suite-windows", "nsh/screens/form/Form.tsx")
        self.assertEqual(windows["lane"], "suite")
        self.assertEqual(windows["check_systems"], [])
        self.assertEqual(windows["nsh_systems"], ["windows"])
        self.assertTrue(windows["nsh_check"])
        self.assertFalse(windows["core_plain"])

        every = self.labeled("ci:suite-all", "crates/bir-core/src/lib.rs")
        self.assertEqual(every["check_systems"], ["macos", "linux", "windows"])
        self.assertEqual(every["nsh_systems"], ["macos", "linux", "windows"])

    def test_ci_suite_linux_and_macos_pick_their_systems(self):
        self.assertEqual(self.labeled("ci:suite-linux", "crates/bir-core/src/lib.rs")["check_systems"], ["linux"])
        self.assertEqual(self.labeled("ci:suite-macos", "crates/bir-core/src/lib.rs")["check_systems"], ["macos"])

    def test_suite_labels_match_case_insensitively_like_github_expressions_and_log_their_spelling(self):
        for label, systems in (("CI:Suite", ["linux", "windows"]), ("ci:SUITE-windows", ["windows"]),
                               ("cı:suite", ["linux", "windows"])):
            with self.subTest(label=label):
                plan = self.labeled(label, "crates/bir-core/src/lib.rs")
                self.assertEqual(plan["lane"], "suite")
                self.assertEqual(plan["chosen_systems"], systems)
                self.assertEqual(plan["check_systems"], systems)
                self.assertEqual(plan["nsh_systems"], systems)
                self.assertIn(f"suite label: {label}", plan["reasons"])

    def test_the_dotless_i_suite_label_plans_the_suite_lane(self):
        plan = self.labeled("cı:suite", "crates/bir-core/src/lib.rs")

        self.assertEqual(plan["lane"], "suite")
        self.assertEqual(plan["chosen_systems"], ["linux", "windows"])

    def test_any_other_label_plans_nothing_even_when_it_starts_with_ci_suite(self):
        for label in ("bug", "ci:suiteful", ""):
            with self.subTest(label=label):
                self.assert_nothing(self.labeled(label, "crates/bir-core/src/lib.rs"))

    def test_the_ci_ok_label_runs_the_quick_lane(self):
        for label in ("ci:ok", "CI:OK"):
            with self.subTest(label=label):
                plan = self.labeled(label, "crates/bir-core/src/lib.rs")
                self.assertEqual(plan["lane"], "quick")
                self.assertEqual((plan["check_systems"], plan["nsh_check"]), (["linux"], True))
                self.assertFalse(plan["check_tests"])
                self.assertEqual(plan["nsh_systems"], [])
                self.assertIn(f"quick-check label: {label}", plan["reasons"])

    def test_the_ci_ok_label_on_a_pull_request_carrying_a_suite_label_still_plans_only_the_quick_checks(self):
        # A ci:suite* label is one request, made by its own labeled event: ci:ok does not ask for the suites again.
        # ci.yml's concurrency keeps the suite run going beside this one (see the concurrency test).
        plan = self.labeled("ci:ok", "crates/bir-core/src/lib.rs", labels=("ci:suite-linux", "ci:ok"))

        self.assertEqual(plan["lane"], "quick")
        self.assertFalse(plan["check_tests"])
        self.assertEqual(plan["nsh_systems"], [])

    def test_the_ci_ok_label_on_a_draft_is_an_explicit_request_and_runs(self):
        plan = self.labeled("ci:ok", "crates/bir-core/src/lib.rs", draft=True)

        self.assertEqual(plan["lane"], "quick")

    def test_a_push_to_a_pull_request_carrying_the_label_still_plans_only_the_quick_checks(self):
        plan = pr("crates/bir-core/src/lib.rs", action="synchronize", labels=("ci:suite",))

        self.assertEqual(plan["lane"], "quick")
        self.assertEqual(plan["check_systems"], ["linux"])
        self.assertFalse(plan["check_tests"])
        self.assertEqual(plan["nsh_systems"], [])

    def test_a_synchronize_can_plan_nothing_for_the_nsh_cancel_only_run(self):
        plan = pr("crates/bir-core/src/lib.rs", action="synchronize", labels=("ci:suite",), sync_lane="none")

        self.assert_nothing(plan)
        self.assertIn("synchronize", " ".join(plan["reasons"]))

    def test_a_suite_label_on_a_draft_is_an_explicit_request_and_runs(self):
        plan = self.labeled("ci:suite", "crates/bir-core/src/lib.rs", draft=True)

        self.assertEqual(plan["lane"], "suite")
        self.assertEqual(plan["nsh_systems"], ["linux", "windows"])

    def test_a_closed_pull_request_with_a_label_event_plans_nothing(self):
        self.assert_nothing(self.labeled("ci:suite", "crates/bir-core/src/lib.rs", state="closed"))


class TestLaneTests(unittest.TestCase):
    def test_the_branch_name_picks_the_systems(self):
        for branch, systems in (("test/linux/x", ["linux"]), ("test/windows/x", ["windows"]),
                                ("test/macos/x", ["macos"]), ("test/all/x", ["macos", "linux", "windows"]),
                                ("test/linux-windows/x", ["linux", "windows"]), ("test/ci-fast-lane", ["linux", "windows"])):
            with self.subTest(branch=branch):
                plan = push_to(branch, "crates/bir-core/src/lib.rs")
                self.assertEqual(plan["lane"], "tests")
                self.assertEqual(plan["check_systems"], systems)
                self.assertEqual(plan["nsh_systems"], systems)
                self.assertTrue(plan["check_tests"])

    def test_app_change_runs_every_suite_but_validation(self):
        plan = push_to("test/linux/x", "crates/bir-core/src/lib.rs")
        self.assertEqual((plan["screens"], plan["build"], plan["nsh_rust"], plan["core_plain"]), (True,) * 4)
        self.assertEqual(plan["validation_systems"], [])
        self.assertEqual((plan["shards"], plan["shard_count"]), ([0, 1, 2, 3], 4))

    def test_the_shard_cut_and_timing_table_run_the_nsh_suite(self):
        for path in ("scripts/nsh_screen_shards.py", "scripts/nsh_screen_test_times.json"):
            with self.subTest(path=path):
                plan = push_to("test/linux-windows/x", path)
                self.assertEqual(plan["nsh_systems"], ["linux", "windows"])
                self.assertTrue(plan["screens"])
                self.assertTrue(ci_plan.NSH_INPUTS.match(path))

    def test_the_blank_oracle_inputs_run_the_macos_nsh_suite(self):
        for path in ("html-frozen/2551q-2018/index.html", "docs/proof/print-oracle/blank-v2-manifest.json"):
            with self.subTest(path=path):
                plan = push_to("test/macos/x", path)
                self.assertEqual(plan["nsh_systems"], ["macos"])
                self.assertTrue(plan["screens"])
                self.assertTrue(ci_plan.NSH_INPUTS.match(path))

    def test_only_screen_tests_run_only_the_screen_tests(self):
        plan = push_to("test/linux/x", "nsh/screens/form/Form.test.tsx", "nsh/lib/dates.test.ts", "docs/x.md")
        self.assertEqual(plan["check_systems"], [])
        self.assertEqual((plan["screens"], plan["build"], plan["nsh_rust"], plan["core_plain"]),
                         (True, False, False, False))
        self.assertEqual(plan["shards"], [0, 1, 2, 3])

    def test_nsh_ui_runs_the_app_suites_but_not_the_workspace_or_core_tests(self):
        plan = push_to("test/linux/x", "nsh/screens/form/Form.tsx")
        self.assertEqual(plan["check_systems"], [])
        self.assertEqual((plan["screens"], plan["build"], plan["nsh_rust"], plan["core_plain"]), (True, True, True, False))

    def test_an_app_file_outside_the_nsh_inputs_runs_only_the_workspace_tests(self):
        plan = push_to("test/linux/x", "crates/bir-cli/src/main.rs")
        self.assertEqual(plan["check_systems"], ["linux"])
        self.assertEqual(plan["nsh_systems"], [])

    def test_installer_runs_only_where_windows_is_tested(self):
        self.assertTrue(push_to("test/windows/x", "packaging/windows/nsh.wxs")["installer"])
        self.assertTrue(push_to("test/x", "nsh/nsh.json")["installer"])
        self.assertFalse(push_to("test/linux/x", "packaging/windows/nsh.wxs")["installer"])
        self.assertEqual(push_to("test/windows/x", "packaging/windows/nsh.wxs")["check_systems"], [])

    def test_docs_only_runs_nothing(self):
        plan = push_to("test/all/x", "docs/x.md", "README.md")
        self.assertEqual(plan["check_systems"], [])
        self.assertEqual(plan["nsh_systems"], [])
        self.assertFalse(plan["installer"])
        self.assertFalse(plan["legacy_in_changes"])
        self.assertFalse(plan["legacy_guard"])

    def test_a_manual_run_on_a_test_branch_keeps_the_legacy_guard_off(self):
        self.assertFalse(manual(ref="refs/heads/test/linux/x")["legacy_guard"])

    def test_unknown_range_runs_every_suite_on_the_chosen_systems(self):
        plan = ci_plan.decide(event="push", ref="refs/heads/test/windows/x", changed=None)
        self.assertEqual(plan["check_systems"], ["windows"])
        self.assertEqual(plan["nsh_systems"], ["windows"])
        self.assertTrue(plan["installer"])
        self.assertFalse(plan["core_plain"])
        self.assertEqual(plan["validation_systems"], [])


class ManualAndNightlyTests(unittest.TestCase):
    def test_branch_defaults_are_linux_and_windows_with_every_suite(self):
        plan = manual()
        self.assertEqual(plan["check_systems"], ["linux", "windows"])
        self.assertEqual(plan["validation_systems"], ["linux", "windows"])
        self.assertEqual(plan["nsh_systems"], ["linux", "windows"])
        self.assertTrue(plan["installer"] and plan["screens"] and plan["build"] and plan["core_plain"])
        self.assertEqual((plan["shards"], plan["shard_count"]), ([0, 1, 2, 3], 4))

    def test_suites_filter_and_shard(self):
        plan = manual(systems="macos", suites="screens", screens="screens/form/**", shard="1")
        self.assertEqual(plan["check_systems"], [])
        self.assertEqual(plan["nsh_systems"], ["macos"])
        self.assertEqual((plan["screens"], plan["build"], plan["nsh_rust"]), (True, False, False))
        self.assertEqual((plan["shards"], plan["shard_count"], plan["screens_filter"]), ([1], 4, "screens/form/**"))
        out = ci_plan.outputs(plan)
        self.assertEqual((out["shards"], out["shard_count"], out["lead_shard"]), ("[1]", "4", "1"))

    def test_without_screen_tests_one_runner_does_the_rest(self):
        plan = manual(systems="linux", suites="build,rust", shard="2")
        self.assertEqual((plan["shards"], plan["shard_count"]), ([0], 1))

    def test_installer_needs_windows_and_validation_follows_the_systems(self):
        self.assertFalse(manual(systems="linux", suites="installer")["installer"])
        self.assertEqual(manual(systems="all", suites="validation")["validation_systems"], ["macos", "linux", "windows"])
        self.assertEqual(manual(systems="all", suites="validation")["nsh_systems"], [])

    def test_main_ignores_narrowing_so_its_caches_stay_complete(self):
        plan = manual(ref="refs/heads/main", systems="linux,windows", suites="screens", screens="screens/x", shard="2")
        self.assertEqual((plan["screens"], plan["build"], plan["nsh_rust"], plan["installer"]), (True,) * 4)
        self.assertEqual((plan["shards"], plan["shard_count"], plan["screens_filter"]), ([0, 1, 2, 3], 4, ""))
        self.assertEqual(plan["check_systems"], ["macos", "linux", "windows"])
        self.assertEqual(plan["nsh_systems"], ["macos", "linux", "windows"])
        out = ci_plan.outputs(plan)
        self.assertEqual((out["shards"], out["shard_count"], out["lead_shard"]), ("[0, 1, 2, 3]", "4", "0"))

    def test_shard_three_is_the_fourth_shard(self):
        plan = manual(systems="linux,windows", suites="screens", shard="3")
        self.assertEqual((plan["shards"], plan["shard_count"]), ([3], 4))
        out = ci_plan.outputs(plan)
        self.assertEqual((out["shards"], out["shard_count"], out["lead_shard"]), ("[3]", "4", "3"))

    def test_bad_inputs_fail(self):
        for inputs in (dict(systems="beos"), dict(suites="lint"), dict(shard="4"), dict(systems=",")):
            with self.subTest(inputs=inputs), self.assertRaises(ci_plan.PlanError):
                manual(**inputs)

    def test_nightly_runs_everything_sharded_on_every_system(self):
        plan = ci_plan.decide(event="schedule", ref="refs/heads/main")
        self.assertEqual(plan["check_systems"], ["macos", "linux", "windows"])
        self.assertEqual(plan["validation_systems"], ["macos", "linux", "windows"])
        self.assertEqual(plan["nsh_systems"], ["macos", "linux", "windows"])
        self.assertTrue(plan["installer"] and plan["screens"] and plan["build"] and plan["nsh_rust"] and plan["core_plain"])
        self.assertEqual((plan["shards"], plan["shard_count"]), ([0, 1, 2, 3], 4))

    def test_linux_release_packages_only_nightly_or_when_asked_for(self):
        self.assertTrue(ci_plan.decide(event="schedule", ref="refs/heads/main")["linux_packages"])
        self.assertTrue(manual(systems="linux", suites="build")["linux_packages"])
        self.assertTrue(manual(ref="refs/heads/main", systems="all")["linux_packages"])
        self.assertFalse(manual(systems="linux", suites="screens")["linux_packages"])
        self.assertFalse(manual(systems="windows", suites="build")["linux_packages"])
        self.assertFalse(push_to("test/all/x", "crates/bir-core/src/lib.rs")["linux_packages"])
        self.assertFalse(pr("nsh/screens/x.tsx")["linux_packages"])

    def test_macos_runs_only_when_the_lane_or_manual_input_asks(self):
        everything = ["crates/bir-core/src/lib.rs", "rules/x.json", "nsh/screens/x.tsx", "packaging/windows/x"]
        asked = [ci_plan.decide(event="schedule", ref="refs/heads/main"), push_to("test/macos/x", *everything),
                 push_to("test/all/x", *everything), manual(systems="macos"), manual(ref="refs/heads/main")]
        not_asked = [pr(*everything, labels=("run-validation",)), pr(), push_to("test/x", *everything),
                     push_to("test/linux/x", *everything), push_to("test/windows/x", *everything), manual(),
                     ci_plan.decide(event="push", ref="refs/heads/main", changed=None)]
        for plan in asked:
            self.assertIn("macos", plan["check_systems"] + plan["nsh_systems"] + plan["validation_systems"])
        for plan in not_asked:
            self.assertNotIn("macos", plan["check_systems"] + plan["nsh_systems"] + plan["validation_systems"])


class OutputTests(unittest.TestCase):
    def test_check_matrix_keeps_each_host_triple_and_lane(self):
        out = ci_plan.outputs(ci_plan.decide(event="schedule", ref="refs/heads/main"))
        self.assertEqual(json.loads(out["check_matrix"]), {"include": [
            {"os": "macos-15", "target": "aarch64-apple-darwin", "tests": True},
            {"os": "ubuntu-22.04", "target": "x86_64-unknown-linux-gnu", "tests": True},
            {"os": "windows-latest", "target": "x86_64-pc-windows-msvc", "tests": True},
        ]})
        self.assertEqual(json.loads(out["validation_matrix"]), ["macos-15", "ubuntu-22.04", "windows-latest"])
        quick = ci_plan.outputs(pr("crates/bir-core/src/lib.rs"))
        self.assertEqual(json.loads(quick["check_matrix"])["include"],
                         [{"os": "ubuntu-22.04", "target": "x86_64-unknown-linux-gnu", "tests": False}])
        self.assertEqual((quick["check"], quick["nsh_check"], quick["nsh_agent_check"], quick["validation"]),
                         ("true", "true", "false", "false"))

    def test_main_writes_the_outputs_and_fails_on_bad_inputs(self):
        with tempfile.TemporaryDirectory() as temp:
            out = Path(temp) / "out"
            env = {**os.environ, "EVENT": "workflow_dispatch", "REF": "refs/heads/feat/x",
                   "IN_SYSTEMS": "linux", "IN_SUITES": "rust", "IN_SCREENS": "", "IN_SHARD": "",
                   "GITHUB_OUTPUT": str(out), "GITHUB_STEP_SUMMARY": ""}
            result = subprocess.run([sys.executable, "-I", str(ROOT / "scripts/ci_plan.py")], env=env,
                                    capture_output=True, text=True, check=False)
            self.assertEqual(result.returncode, 0, result.stderr)
            values = dict(line.split("=", 1) for line in out.read_text().splitlines())
            self.assertEqual((values["check"], values["nsh_linux"], values["core_plain"]), ("true", "true", "true"))
            env["IN_SUITES"] = "lint"
            result = subprocess.run([sys.executable, "-I", str(ROOT / "scripts/ci_plan.py")], env=env,
                                    capture_output=True, text=True, check=False)
            self.assertEqual(result.returncode, 1)
            self.assertIn("::error::unknown suite", result.stdout)

    def test_main_reports_a_bad_timing_table_as_one_error_line(self):
        timing = ROOT / "scripts" / "nsh_screen_test_times.json"
        original = timing.read_bytes()
        with tempfile.TemporaryDirectory() as temp:
            env = {**os.environ, "EVENT": "workflow_dispatch", "REF": "refs/heads/feat/x",
                   "IN_SYSTEMS": "linux", "IN_SUITES": "screens", "IN_SCREENS": "", "IN_SHARD": "",
                   "GITHUB_OUTPUT": str(Path(temp) / "out"), "GITHUB_STEP_SUMMARY": ""}
            try:
                timing.write_text('{"files": {}}', encoding="utf-8")
                result = subprocess.run([sys.executable, "-I", str(ROOT / "scripts/ci_plan.py")], env=env,
                                        capture_output=True, text=True, check=False)
            finally:
                timing.write_bytes(original)
            self.assertEqual(result.returncode, 1)
            self.assertIn("::error::invalid scripts/nsh_screen_test_times.json:", result.stdout)
            self.assertNotIn("Traceback", result.stdout + result.stderr)

    @unittest.skipIf(shutil.which("git") is None, "needs git")
    def test_a_code_file_moved_into_docs_is_not_a_docs_only_change(self):
        # git's rename detection prints only the NEW path, so a script moved to docs/ would look like one docs file
        # while a code input is deleted. The planner must see both paths.
        with tempfile.TemporaryDirectory() as temp:
            def git(*args):
                subprocess.run(["git", "-C", temp, "-c", "user.name=t", "-c", "user.email=t@example.com",
                                "-c", "commit.gpgsign=false", *args], check=True, capture_output=True)
            git("init", "-q", "-b", "main")
            (Path(temp) / "scripts").mkdir()
            (Path(temp) / "scripts/foo.py").write_text("print('a tool that a test relies on')\n" * 5)
            git("add", "."); git("commit", "-q", "-m", "base")
            (Path(temp) / "docs/old").mkdir(parents=True)
            git("mv", "scripts/foo.py", "docs/old/foo.py"); git("commit", "-q", "-m", "move")
            here = os.getcwd()
            os.chdir(temp)
            try:
                changed = ci_plan.changed_files(dict(EVENT="pull_request", PR_BASE="HEAD~1", PR_HEAD="HEAD"))
            finally:
                os.chdir(here)
            self.assertEqual(sorted(changed), ["docs/old/foo.py", "scripts/foo.py"])
            self.assertFalse(ci_plan.what_changed(changed)["docs_only"])

    @unittest.skipIf(os.name == "nt", "the git stub is a shell script; the plan runs on Linux")
    def test_changed_files_reads_the_right_range(self):
        with tempfile.TemporaryDirectory() as temp:
            stub = Path(temp) / "git"
            stub.write_text('#!/bin/sh\nfor last; do :; done\necho "$last" >> "$GIT_LOG"\necho a.rs\n')
            stub.chmod(0o755)
            log = Path(temp) / "log"
            saved = dict(os.environ)
            os.environ.update(PATH=f"{temp}{os.pathsep}{saved['PATH']}", GIT_LOG=str(log))
            try:
                cases = [
                    (dict(EVENT="pull_request", PR_BASE="b", PR_HEAD="h"), "b...h"),
                    (dict(EVENT="push", REF="refs/heads/test/linux/x", PUSH_BEFORE="0" * 40, PUSH_AFTER="a"),
                     "origin/main...HEAD"),
                    (dict(EVENT="push", REF="refs/heads/main", PUSH_BEFORE="p", PUSH_AFTER="a"), "p..a"),
                ]
                for env, span in cases:
                    with self.subTest(span=span):
                        self.assertEqual(ci_plan.changed_files(env), ["a.rs"])
                        self.assertEqual(log.read_text().splitlines()[-1], span)
                self.assertIsNone(ci_plan.changed_files(dict(EVENT="push", REF="refs/heads/main",
                                                             PUSH_BEFORE="0" * 40, PUSH_AFTER="a")))
            finally:
                os.environ.clear()
                os.environ.update(saved)


class WorkflowTests(unittest.TestCase):
    @staticmethod
    def step(job_text: str, name: str) -> str:
        match = re.search(rf"(?ms)^    - name: {re.escape(name)}\n(.*?)(?=^    - |\Z)", job_text)
        if match is None:
            raise AssertionError(f"missing step {name}")
        return match.group(0)

    def test_workspace_python_and_rust_tests_do_not_hide_each_other_and_are_summarized(self):
        check = job(CI, "check")
        python_step = self.step(check, "Test Python scripts")
        self.assertIn("if: ${{ !cancelled() }}", python_step)
        self.assertIn("shell: bash", python_step)
        self.assertIn("python -m unittest discover -s scripts/tests -v", python_step)
        self.assertIn("tee tmp/ci-test-logs/python-tests.txt", python_step)

        rust_step = self.step(check, "Test")
        self.assertIn("if: ${{ matrix.tests && !cancelled() }}", rust_step)
        self.assertIn("shell: bash", rust_step)
        self.assertIn("cargo test --locked --workspace --no-fail-fast", rust_step)
        self.assertIn("tee tmp/ci-test-logs/rust-tests.txt", rust_step)
        self.assertNotIn("continue-on-error", python_step + rust_step)

        summary = self.step(check, "Summarize failing tests")
        self.assertIn("if: ${{ !cancelled() }}", summary)
        self.assertIn("python scripts/ci/test_failure_summary.py "
                      "tmp/ci-test-logs/python-tests.txt tmp/ci-test-logs/rust-tests.txt", summary)
        self.assertLess(check.index("    - name: Test Python scripts\n"), check.index("    - name: Test\n"))
        self.assertLess(check.index("    - name: Test\n"), check.index("    - name: Summarize failing tests\n"))

        for name in ("Install Linux Dependencies", "Restore OpenSSL", "Install Windows Dependencies"):
            with self.subTest(step=name):
                setup = self.step(check, name)
                self.assertIn("!cancelled()", setup)
                self.assertIn("(matrix.tests || success())", setup)
        display = self.step(check, "Start virtual display")
        self.assertIn("matrix.tests && !cancelled()", display)

    def test_poppler_is_pinned_and_only_installed_for_rendered_parity(self):
        check = job(CI, "check")
        self.assertNotIn("poppler", self.step(check, "Install Linux Dependencies").lower())

        install = self.step(check, "Install Poppler for rendered parity tests")
        self.assertIn("matrix.tests && !cancelled()", install)
        self.assertNotIn("(matrix.tests || success())", install)
        self.assertEqual(install.count("uses: ./.github/actions/poppler"), 1)

        self.assertIn("if: runner.os == 'Linux'", POPPLER_ACTION)
        self.assertIn("if: runner.os == 'Windows'", POPPLER_ACTION)
        self.assertIn("if: runner.os == 'macOS'", POPPLER_ACTION)
        self.assertIn("poppler-utils=22.02.0-2ubuntu0.15", POPPLER_ACTION)
        self.assertIn("--version 0.89.0", POPPLER_ACTION)
        self.assertIn("version=26.12.0", POPPLER_ACTION)
        self.assertIn("bottle_sha256=22deacd14681f3a323f86b53f20a8e09c150327610156e982b7b7b46ccc311bb", POPPLER_ACTION)
        self.assertNotIn("brew install poppler", POPPLER_ACTION)

        workspace_test_files = []
        for workflow in sorted((ROOT / ".github/workflows").glob("*.yml")):
            lines = workflow.read_text(encoding="utf-8").splitlines()
            commands = [index for index, line in enumerate(lines)
                        if "cargo test --locked --workspace" in line and not line.lstrip().startswith("#")]
            if not commands:
                continue
            with self.subTest(workflow=workflow.name):
                for command in commands:
                    containing_job = workflow_job(lines, command)
                    self.assertIn("uses: ./.github/actions/poppler", containing_job,
                                  "workspace tests run without the pinned Poppler install")
                    self.assertLess(containing_job.index("uses: ./.github/actions/poppler"),
                                    containing_job.index("cargo test --locked --workspace"),
                                    "the pinned Poppler install is after the workspace tests")
            workspace_test_files.append(workflow.name)
        self.assertEqual(workspace_test_files,
                         ["ci.yml", "html-candidate-certification.yml", "release-macos.yml", "release.yml"])

    def test_windows_script_tests_are_planned_for_script_inputs_and_count_in_the_gates(self):
        changes = job(CI, "changes")
        self.assertIn("      scripts_windows: ${{ steps.decide.outputs.scripts_windows }}\n", changes)
        windows = job(CI, "scripts-windows")
        self.assertIn("    needs: changes\n    if: needs.changes.outputs.scripts_windows == 'true'\n"
                      "    runs-on: windows-latest\n", windows)
        self.assertIn("python-version: '3.13'", windows)
        self.assertIn("toolchain: 1.99.0", windows)
        self.assertIn("Install-PinnedPrebuiltTool 'just' $version", windows)
        self.assertIn("run: python scripts/sharded_unittest.py ${{ matrix.shard }} 2 -v", windows)
        self.assertIn("shard: [0, 1]", windows)
        for gate_name in ("ci-ok", "tests-ok"):
            with self.subTest(gate=gate_name):
                gate = job(CI, gate_name)
                self.assertIn("needs: [ changes, check, nsh-check, nsh-agent-check, windows-setup, scripts, scripts-windows, "
                              "validation-rules-v1, validation-rules-v2, legacy-guard ]", gate)
                self.assertIn("SCRIPTS_WINDOWS: ${{ needs.scripts-windows.result }}", gate)
                self.assertIn("WANT_SCRIPTS_WINDOWS: ${{ needs.changes.outputs.scripts_windows }}", gate)
                self.assertIn('expect scripts-windows "$SCRIPTS_WINDOWS" "$WANT_SCRIPTS_WINDOWS"', gate)

    def test_both_workflows_plan_with_the_same_script_and_concurrency(self):
        # A non-suite labeled event gets its own group (its run id) and cancels nothing: it must not cancel the pull
        # request's quick run. A ci:suite* labeled event stays in the pull request's group, so it replaces that quick
        # run with quick + suites, and a later push replaces it in turn. ci.yml treats ci:ok the same way: its run
        # IS the pull request's current quick run, so it joins the group and cancels the stale one — while nsh.yml
        # plans no jobs for it at all, so there it stays a plain non-suite label that cancels nothing.
        # The main and test/** rules are unchanged.
        def concurrency(group_excludes: str, cancel_includes: str) -> str:
            non_suite_label = ("github.event_name == 'pull_request' && github.event.action == 'labeled' "
                               "&& github.event.label.name != 'ci:suite' && github.event.label.name != 'ci:suite-linux' "
                               "&& github.event.label.name != 'ci:suite-windows' && github.event.label.name != 'ci:suite-macos' "
                               "&& github.event.label.name != 'ci:suite-all'" + group_excludes)
            suite_label_or_other_event = ("github.event_name != 'pull_request' || github.event.action != 'labeled' "
                                          "|| github.event.label.name == 'ci:suite' || github.event.label.name == 'ci:suite-linux' "
                                          "|| github.event.label.name == 'ci:suite-windows' "
                                          "|| github.event.label.name == 'ci:suite-macos' "
                                          "|| github.event.label.name == 'ci:suite-all'" + cancel_includes)
            return (
                "  group: ${{ github.workflow }}-${{ " + non_suite_label + " && github.run_id || github.event.pull_request.number || "
                "(github.ref == 'refs/heads/main' && github.run_id) || github.ref }}\n"
                "  cancel-in-progress: ${{ (" + suite_label_or_other_event + ") && "
                "(github.event_name == 'pull_request' || github.ref != 'refs/heads/main') }}\n"
            )
        # Except on a pull request that carries a ci:suite* label: there the run in the group may be that label's
        # suite run, so ci:ok takes a group of its own and cancels nothing.
        carries_suite = " || ".join(f"contains(github.event.pull_request.labels.*.name, '{name}')"
                                    for name in ci_plan.SUITE_LABEL_SYSTEMS)
        self.assertIn(concurrency(f" && (github.event.label.name != 'ci:ok' || {carries_suite})",
                                  f" || (github.event.label.name == 'ci:ok' && !({carries_suite}))"), CI)
        self.assertIn(concurrency("", ""), NSH)
        for workflow in (CI, NSH):
            self.assertIn("run: python3 -I scripts/ci_plan.py", workflow)
            self.assertIn('cron: "0 18 * * *"', workflow)
            for name in ("systems", "suites", "screens", "shard"):
                self.assertRegex(workflow, rf"(?m)^      {name}:\n        description:")

    def test_triggers(self):
        self.assertIn('    branches: [ "main", "codex/**", "test/**" ]\n  pull_request:\n', CI)
        # `closed` is there to cancel the pull request's runs; the plan and the jobs' `if` make it run nothing.
        # `labeled` is the suite request or the ci:ok quick request; ci_plan.py decides which label names count.
        # `synchronize` stays so a push cancels the stale run; it plans nothing on the pull-request lane.
        self.assertIn("    types: [ synchronize, ready_for_review, closed, labeled ]\n", CI)
        self.assertIn("        ACTION: ${{ github.event.action }}\n        LABEL: ${{ github.event.label.name }}\n",
                      job(CI, "changes"))
        self.assertIn('        PR_SYNC_LANE: "none"\n', job(CI, "changes"))
        self.assertIn('  push:\n    branches: [ "test/**" ]\n  pull_request:\n', NSH)
        self.assertIn('  pull_request:\n    branches: [ "main", "gol/**", "codex/**", "feat/**" ]\n', NSH)
        self.assertIn('    types: [ labeled, synchronize ]\n', NSH)
        self.assertNotIn("paths:", NSH)
        for workflow in (CI, NSH):
            self.assertRegex(workflow, r'(?m)^      systems:\n        description: .*\n        type: string\n        default: "linux,windows"$')

    def test_nsh_synchronize_and_non_suite_label_runs_have_no_jobs(self):
        plan = job(NSH, "plan")
        suite_names = " || ".join(f"github.event.label.name == '{name}'" for name in ci_plan.SUITE_LABEL_SYSTEMS)
        expected_if = (f"    if: ${{{{ {NOT_CLOSED_OR_DRAFT} && github.event.action != 'synchronize' "
                       f"&& (github.event.action != 'labeled' || {suite_names}) }}}}\n")
        self.assertIn(expected_if, plan)
        self.assertIn("          PR_SYNC_LANE: none\n", plan)
        for name in ("nsh-macos", "nsh-linux", "nsh-windows", "core-plain-test", "linux-packages", "tests-ok"):
            self.assertIn("needs.plan.outputs", job(NSH, name), name)

    def test_docs_only_legacy_scans_run_inside_changes_and_the_legacy_job_plans_nothing(self):
        changes = job(CI, "changes")
        for output in ("docs_only", "legacy_in_changes", "legacy_guard"):
            self.assertIn(f"      {output}: ${{{{ steps.decide.outputs.{output} }}}}\n", changes)
        for script in ("check_no_legacy_desktop.py", "check_no_bir_shell.py"):
            self.assertIn(f"      if: steps.decide.outputs.legacy_in_changes == 'true'\n"
                          f"      run: python3 -I scripts/{script}\n", changes)
        guard = job(CI, "legacy-guard")
        self.assertIn("needs.changes.outputs.legacy_guard == 'true'", guard)
        for gate_name in ("ci-ok", "tests-ok"):
            self.assertIn("WANT_LEGACY_GUARD: ${{ needs.changes.outputs.legacy_guard }}", job(CI, gate_name))

    def test_non_suite_labels_never_create_checks_named_ci_ok_or_tests_ok(self):
        gate = job(CI, "ci-ok")
        self.assertIn(CI_OK_NAME, gate)
        self.assertLess(gate.index(CI_OK_LANE_NONE), gate.index(CI_OK_CLOSED))
        self.assertLess(gate.index(CI_OK_LANE_NONE), gate.index("&& 'not-ready'"))
        self.assertLess(gate.index(CI_OK_LANE_NONE), gate.index("&& 'ci-ok'"))

        ci_proof = job(CI, "tests-ok")
        self.assertIn(CI_TESTS_OK_NAME, ci_proof)
        self.assertLess(ci_proof.index(CI_TESTS_OK_LANE), ci_proof.index("&& 'tests-ok'"))
        nsh_proof = job(NSH, "tests-ok")
        self.assertIn(NSH_TESTS_OK_NAME, nsh_proof)
        self.assertLess(nsh_proof.index(NSH_TESTS_OK_LANE), nsh_proof.index("&& 'tests-ok'"))

    def test_a_drafts_empty_run_is_named_not_ready_until_a_suite_label_or_ready_for_review(self):
        gate = job(CI, "ci-ok")
        self.assertIn(CI_OK_NAME, gate)
        self.assertIn("github.event.pull_request.draft", DRAFT_NOT_READY)
        self.assertLess(gate.index("&& 'not-ready'"), gate.index("&& 'ci-ok'"))

    def test_a_closed_pull_requests_empty_run_is_named_closed(self):
        gate = job(CI, "ci-ok")
        self.assertIn(CI_OK_CLOSED, gate)
        self.assertLess(gate.index(CI_OK_CLOSED), gate.index("&& 'not-ready'"))
        self.assertLess(gate.index(CI_OK_CLOSED), gate.index("&& 'ci-ok'"))

    def test_workflow_label_comparisons_and_the_planner_follow_githubs_case_insensitive_equality(self):
        for workflow, extra in ((CI, {ci_plan.QUICK_LABEL}), (NSH, set())):
            compared = re.findall(r"github\.event\.label\.name\s*[!=]=\s*'([^']+)'", workflow)
            self.assertEqual({name.upper() for name in compared},
                             {name.upper() for name in ci_plan.SUITE_LABEL_SYSTEMS}
                             | {name.upper() for name in extra})
            for label in ("CI:Suite", "ci:SUITE-windows", "cı:suite"):
                self.assertTrue(any(label.upper() == name.upper() for name in compared), label)
        planner_source = (ROOT / "scripts/ci_plan.py").read_text(encoding="utf-8")
        self.assertNotIn(".casefold()", planner_source)
        self.assertIn("label.upper()", planner_source)
        self.assertIn("wanted.upper()", planner_source)
        for label, systems in (("CI:Suite", ["linux", "windows"]), ("ci:SUITE-windows", ["windows"]),
                               ("cı:suite", ["linux", "windows"])):
            with self.subTest(label=label):
                plan = pr("crates/bir-core/src/lib.rs", action="labeled", label=label)
                self.assertEqual(plan["lane"], "suite")
                self.assertEqual(plan["chosen_systems"], systems)

    def test_both_workflows_pass_the_label_event_to_the_planner_only_through_env(self):
        for workflow, job_name in ((CI, "changes"), (NSH, "plan")):
            with self.subTest(workflow=job_name):
                text = job(workflow, job_name)
                decide = text.split("      run: python3 -I scripts/ci_plan.py", 1)[0]
                self.assertIn("ACTION: ${{ github.event.action }}\n", decide)
                self.assertIn("LABEL: ${{ github.event.label.name }}\n", decide)
                self.assertIn("PR_STATE: ${{ github.event.pull_request.state }}\n", decide)
                self.assertIn("DRAFT: ${{ github.event.pull_request.draft }}\n", decide)
                self.assertIn("PR_BASE: ${{ github.event.pull_request.base.sha }}\n", decide)
                self.assertIn("PR_HEAD: ${{ github.event.pull_request.head.sha }}\n", decide)
                run_script = text.split("      run: python3 -I scripts/ci_plan.py", 1)[1]
                self.assertNotIn("github.event", run_script)

    def test_check_job_serves_both_lanes(self):
        check = job(CI, "check")
        header, steps = check.split("    steps:\n", maxsplit=1)
        self.assertRegex(header, r"(?m)^    needs: changes\s*$")
        self.assertRegex(header, r"(?m)^    if: needs\.changes\.outputs\.check == 'true'\s*$")
        self.assertIn("matrix: ${{ fromJSON(needs.changes.outputs.check_matrix) }}", header)
        self.assertNotIn("needs.changes.outputs", steps)
        self.assertRegex(steps, r"(?m)^    - name: Page-versus-print audit \(all 43 forms\)\n      if: matrix\.tests\n")
        # Only a complete (test-lane) run on main writes the shared workspace cache.
        self.assertIn("save-if: ${{ github.ref == 'refs/heads/main' && matrix.tests }}", steps)
        # The quick lane keeps formatting, clippy, the direct-bir checks and the production boundary.
        for command in ("cargo fmt --all -- --check", "cargo clippy --locked --workspace -- -D warnings",
                        "cargo clippy --locked -p bir-core --features direct-bir -- -D warnings",
                        "cargo run -q --locked -p bir-rules-codegen -- status --boundaries-only"):
            run = steps.index(command)
            self.assertNotIn("matrix.tests", steps[steps.rindex("    - name:", 0, run):run])

    def test_ci_ok_is_the_single_gate(self):
        gate = job(CI, "ci-ok")
        # Not always(): in a run being cancelled (a newer push, or the pull request closing) it would run and report a
        # red ci-ok on the commit.
        self.assertIn(f"    if: ${{{{ !cancelled() && needs.changes.outputs.lane != 'none' && {NOT_CLOSED_OR_DRAFT} }}}}\n",
                      gate)
        needs = re.search(r"(?m)^    needs: \[(.*)\]\s*$", gate)
        assert needs is not None
        self.assertEqual([name.strip() for name in needs.group(1).split(",")],
                         ["changes", "check", "nsh-check", "nsh-agent-check", "windows-setup", "scripts", "scripts-windows",
                          "validation-rules-v1", "validation-rules-v2", "legacy-guard"])
        self.assertIn('[[ "$CHANGES" == success ]]', gate)
        self.assertIn(CI_OK_NAME, gate)
        for name in ("check", "nsh-check", "nsh-agent-check", "windows-setup", "scripts", "scripts-windows",
                     "validation-rules-v1", "validation-rules-v2", "legacy-guard"):
            self.assertIn(f"expect {name} ", gate)
        # Folded into ci-ok; nothing waits for a runner just to read two results.
        self.assertNotIn("\n  validation-rules:\n", CI)

    def test_tests_ok_gates_suite_label_runs_in_both_workflows(self):
        ci_gate = job(CI, "tests-ok")
        self.assertIn(CI_TESTS_OK_NAME, ci_gate)
        self.assertIn("always() && github.event_name == 'pull_request' && needs.changes.outputs.lane == 'suite'", ci_gate)
        self.assertIn("needs: [ changes, check, nsh-check, nsh-agent-check, windows-setup, scripts, scripts-windows, "
                      "validation-rules-v1, validation-rules-v2, legacy-guard ]", ci_gate)
        for name in ("check", "nsh-check", "nsh-agent-check", "windows-setup", "scripts", "scripts-windows",
                     "validation-rules-v1", "validation-rules-v2", "legacy-guard"):
            self.assertIn(f"expect {name} ", ci_gate)

        plan_job = job(NSH, "plan")
        self.assertIn("lane: ${{ steps.decide.outputs.lane }}", plan_job)
        windows = job(NSH, "nsh-windows")
        self.assertIn("shard: ${{ fromJSON(needs.plan.outputs.shards) }}", windows)
        self.assertIn("SHARDS: ${{ needs.plan.outputs.shard_count }}", windows)
        nsh_gate = job(NSH, "tests-ok")
        self.assertIn(NSH_TESTS_OK_NAME, nsh_gate)
        self.assertIn("always() && github.event_name == 'pull_request' && needs.plan.outputs.lane == 'suite'", nsh_gate)
        self.assertIn("needs: [ plan, nsh-macos, nsh-linux, nsh-windows, nsh-windows-build, core-plain-test, linux-packages ]", nsh_gate)
        for name in ("nsh-macos", "nsh-linux", "nsh-windows", "nsh-windows-build", "core-plain-test", "linux-packages"):
            self.assertIn(f"expect {name} ", nsh_gate)

    def test_every_heavy_job_waits_for_the_plan(self):
        for name, flag in (("windows-setup", "installer"), ("nsh-check", "nsh_check"),
                           ("nsh-agent-check", "nsh_agent_check"), ("scripts", "scripts"),
                           ("scripts-windows", "scripts_windows"),
                           ("validation-rules-v1", "validation"), ("validation-rules-v2", "validation")):
            self.assertIn(f"    if: needs.changes.outputs.{flag} == 'true'\n", job(CI, name))
        for name, flag in (("nsh-macos", "nsh_macos"), ("nsh-linux", "nsh_linux"), ("nsh-windows", "nsh_windows"),
                           ("nsh-windows-build", "nsh_windows"), ("core-plain-test", "core_plain")):
            self.assertIn(f"    needs: plan\n    if: needs.plan.outputs.{flag} == 'true'\n", job(NSH, name))

    def test_a_closed_or_draft_pull_request_takes_no_runner(self):
        """Every job's `if` is false for a closed or draft pull request: it carries the condition itself, needs a job
        that does (with no status function in its `if`), runs only for a push or the schedule, or is the suite-label
        gate. That gate may run for a draft only when the planner has already decided the label is a suite label."""
        names = re.findall(r"(?m)^  ([a-z][a-z0-9-]*):\n", CI.split("\njobs:\n", 1)[1])
        self.assertIn("ci-ok", names)
        guarded: set[str] = set()
        for _ in names:
            for name in names:
                text = job(CI, name)
                condition = (re.search(r"(?m)^    if: (.*)$", text) or [None, ""])[1]
                needs = re.search(r"(?m)^    needs: (.*)$", text)
                needed = re.findall(r"[a-z][a-z0-9-]*", needs.group(1)) if needs else []
                if (NOT_CLOSED_OR_DRAFT in condition
                        or (needed and not re.search(r"\b(always|cancelled|failure)\(\)", condition)
                            and set(needed) <= guarded)
                        or "(github.event_name == 'schedule' || github.event_name == 'push')" in condition
                        or ("needs.changes.outputs.lane == 'suite'" in condition
                            and "github.event_name == 'pull_request'" in condition)):
                    guarded.add(name)
        self.assertEqual(sorted(set(names) - guarded), [])
        for name in ("changes", "legacy-guard", "ci-ok"):
            self.assertIn(NOT_CLOSED_OR_DRAFT, job(CI, name), name)

    def test_quick_and_test_jobs_build_without_incremental_data(self):
        self.assertIn('env:\n  CARGO_TERM_COLOR: always\n', CI)
        self.assertRegex(CI.split("\njobs:\n", 1)[0], r'(?m)^  CARGO_INCREMENTAL: "0"$')
        self.assertIn('      CARGO_INCREMENTAL: "0"\n      CARGO_PROFILE_DEV_DEBUG: "0"\n', job(CI, "nsh-check"))

    def test_branches_never_save_caches(self):
        for workflow in (CI, NSH):
            for save in re.finditer(r"(?ms)^ +- name: Save [^\n]*\n +if: ([^\n]*)\n", workflow):
                self.assertIn("github.ref == 'refs/heads/main'", save.group(1))
            self.assertNotIn("uses: actions/cache@v4", workflow)

    def test_only_main_lead_shards_save_the_sharded_app_dependency_caches(self):
        action = (ROOT / ".github/actions/cargo/action.yml").read_text(encoding="utf-8")
        self.assertIn('  save:\n', action)
        self.assertIn('    default: "true"\n', action)
        self.assertIn("uses: actions/cache@v4", action)
        self.assertIn("github.ref == 'refs/heads/main' && runner.environment == 'github-hosted' && inputs.save == 'true'", action)
        self.assertIn("github.ref != 'refs/heads/main' || inputs.save != 'true'", action)
        lead = "save: ${{ matrix.shard == fromJSON(needs.plan.outputs.lead_shard) && 'true' || 'false' }}"
        for name in ("nsh-macos", "nsh-linux", "nsh-windows"):
            self.assertIn(lead, job(NSH, name), name)
        self.assertNotIn(lead, job(NSH, "nsh-windows-build"))

    def test_release_package_jobs_do_not_save_their_large_cargo_caches(self):
        for name in ("release-linux.yml", "release-windows.yml"):
            workflow = (ROOT / ".github/workflows" / name).read_text(encoding="utf-8")
            self.assertIn('          save: "false"\n', workflow)

        macos = (ROOT / ".github/workflows/release-macos.yml").read_text(encoding="utf-8")
        self.assertEqual(macos.count("save-if: false"), 2)

        # Cache storage is account-wide. A Rust dependency cache may save only when the call says so
        # explicitly, or when the step or job is gated by ref so it cannot silently win a shared key.
        for path in sorted((ROOT / ".github/workflows").glob("*.yml")):
            lines = path.read_text(encoding="utf-8").splitlines()
            for index, line in enumerate(lines):
                cargo = "uses:" in line and "actions/cargo" in line
                rust_cache = "uses: Swatinem/rust-cache" in line
                if not (cargo or rust_cache):
                    continue
                step = workflow_step(lines, index)
                job_text = workflow_job(lines, index)
                gated = ("github.ref == 'refs/heads/main'" in step or "github.ref == 'refs/heads/main'" in job_text
                         or "github.ref != 'refs/heads/main'" in step or "github.ref != 'refs/heads/main'" in job_text)
                explicit = re.search(r"(?m)^\s+save:\s", step) if cargo else re.search(r"(?m)^\s+save-if:\s", step)
                self.assertTrue(explicit or gated, f"{path}:{index + 1} saves implicitly")

    def test_linux_packages_are_called_without_secrets_or_a_tag(self):
        call = job(NSH, "linux-packages")
        self.assertIn("    needs: plan\n    if: needs.plan.outputs.linux_packages == 'true'\n", call)
        self.assertIn("uses: ./.github/workflows/release-linux.yml", call)
        self.assertIn('      tag: ""\n', call)
        self.assertNotIn("secrets", call)
        linux = (ROOT / ".github/workflows/release-linux.yml").read_text(encoding="utf-8")
        self.assertNotIn("contents: write", linux)
        self.assertNotIn("gh release", linux)

    def test_nsh_check_reads_the_pin_from_kit_pins_toml(self):
        self.assertEqual(CI.count("c47f05efb2aa2f3f8e6028400a51a060d24e16a6"), 0)
        self.assertIn("./buwiz-forms/.github/actions/kit-pins", job(CI, "nsh-check"))
        self.assertIn("steps.pin.outputs.kit_ref", job(CI, "nsh-check"))
        self.assertIn("run: just nsh-check -v", job(CI, "nsh-check"))

    def test_agent_compile_check_compiles_the_linux_plug_and_counts_in_ci_ok(self):
        agent = job(CI, "nsh-agent-check")
        self.assertIn("cargo test --locked --manifest-path nsh/Cargo.toml --features agent --no-run", agent)
        self.assertIn("sudo bash buwiz-forms/scripts/ci/apt_update.sh", agent)
        gate = job(CI, "ci-ok")
        self.assertIn("NSH_AGENT_CHECK: ${{ needs.nsh-agent-check.result }}", gate)
        self.assertIn("WANT_NSH_AGENT_CHECK: ${{ needs.changes.outputs.nsh_agent_check }}", gate)
        self.assertIn('expect nsh-agent-check "$NSH_AGENT_CHECK" "$WANT_NSH_AGENT_CHECK"', gate)

    def test_main_failures_open_an_issue_but_cancellations_do_not(self):
        report = job(CI, "main-report")
        self.assertRegex(report, r"(?m)^    needs: \[ ci-ok \]\s*$")
        self.assertIn("needs.ci-ok.result == 'failure'", report)
        self.assertIn("github.ref == 'refs/heads/main'", report)

    def test_the_ci_docs_state_the_docs_only_cost_and_the_script_input_docs(self):
        docs = (ROOT / "docs/CI.md").read_text(encoding="utf-8")
        self.assertIn("two small Linux jobs (`changes`, then `ci-ok`) and one dependency wait", docs)
        self.assertIn("--no-fail-fast", docs)
        self.assertIn("Python script tests (Windows)", docs)
        self.assertIn("`scripts/`, `.githooks/`, `.github/workflows/` or the `justfile`", docs)
        for path in ci_plan.SCRIPT_INPUT_DOCS:
            self.assertIn(path.rstrip("/"), docs)


class MeasuredScreenShardTests(unittest.TestCase):
    def test_unknown_files_use_the_deterministic_fallback(self):
        files = ["a-unknown.test.ts", "z-unknown.test.tsx"]
        first = nsh_screen_shards.assign(files, 2, "linux", 0)
        second = nsh_screen_shards.assign(files, 2, "linux", 0)
        self.assertEqual(first, second)
        weights = nsh_screen_shards.weights(files, "linux")
        fallback = float(nsh_screen_shards.table()["fallback_seconds"])
        self.assertEqual(set(weights.values()), {fallback})

    def test_the_measured_cut_covers_the_full_list_exactly_once_per_platform(self):
        files = subprocess.check_output(
            ["git", "ls-files", "--", "*.test.ts", "*.test.tsx"], cwd=ROOT / "nsh", text=True).splitlines()
        files = sorted(name for name in files if not name.startswith("verify/"))
        self.assertGreater(len(files), 200)
        for platform, lead_cost in (("windows", "0"), ("linux", "")):
            with self.subTest(platform=platform):
                old = os.environ.get("LEAD_COST_SECONDS")
                try:
                    if lead_cost:
                        os.environ["LEAD_COST_SECONDS"] = lead_cost
                    else:
                        os.environ.pop("LEAD_COST_SECONDS", None)
                    shards = nsh_screen_shards.assign(files, ci_plan.SHARDS, platform, 0)
                finally:
                    if old is None:
                        os.environ.pop("LEAD_COST_SECONDS", None)
                    else:
                        os.environ["LEAD_COST_SECONDS"] = old
                seen = [name for shard in shards for name in shard]
                self.assertEqual(sorted(seen), files)
                self.assertEqual(len(seen), len(set(seen)))
                weights = nsh_screen_shards.weights(files, platform)
                fixed = 0.0 if platform == "windows" else float(
                    nsh_screen_shards.table()["measured_overhead"]["linux"]["lead_steps_seconds"])
                loads = [sum(weights[name] for name in shard) + (fixed if index == 0 else 0.0)
                         for index, shard in enumerate(shards)]
                self.assertLessEqual(max(loads), min(loads) * 1.3)

    def test_the_helper_entry_point_covers_the_full_list_exactly_once_per_platform(self):
        files = subprocess.check_output(
            ["git", "ls-files", "--", "*.test.ts", "*.test.tsx"], cwd=ROOT / "nsh", text=True).splitlines()
        files = sorted(name for name in files if not name.startswith("verify/"))
        helper = ROOT / "scripts" / "nsh_screen_shards.py"
        count = 4
        for platform in ("windows", "linux"):
            shards = []
            for shard in range(count):
                env = dict(os.environ, RUNNER_OS=platform, SHARDS=str(count), SHARD=str(shard))
                if platform == "windows":
                    env["LEAD_COST_SECONDS"] = "0"
                else:
                    env.pop("LEAD_COST_SECONDS", None)
                result = subprocess.run([sys.executable, str(helper)], input="\n".join(files) + "\n",
                                        env=env, capture_output=True, text=True, check=False)
                self.assertEqual(result.returncode, 0, result.stderr)
                shards.append(set(result.stdout.splitlines()))
            union = set().union(*shards)
            self.assertEqual(sorted(union), files)
            for left in range(count):
                for right in range(left + 1, count):
                    self.assertFalse(shards[left] & shards[right], f"{platform} shards {left}/{right} overlap")

    def test_the_helper_rejects_nan_zero_and_negative_times(self):
        original = nsh_screen_shards.table
        data = json.loads(json.dumps(original()))
        try:
            for bad in (0, -1, float("nan")):
                broken = json.loads(json.dumps(data))
                broken["files"]["bad.test.ts"] = {"windows": bad, "linux": 1.0}
                nsh_screen_shards.table = lambda broken=broken: broken
                with self.subTest(bad=bad), self.assertRaisesRegex(ValueError, "positive finite"):
                    nsh_screen_shards.weights(["bad.test.ts"], "windows")
        finally:
            nsh_screen_shards.table = original


@unittest.skipIf(os.name == "nt" or shutil.which("bash") is None, "the shard script runs on macOS and Linux")
class ScreenShardTests(unittest.TestCase):
    FILES = ["a.test.ts", "b.test.tsx", "lib/c.test.ts", "screens/form/d.test.tsx", "screens/form/e.test.tsx",
             "screens/form2/f.test.tsx", "screens/home/g.test.tsx"]
    IGNORED = ["verify/v.test.tsx", "node_modules/n.test.ts", ".nsh/h.test.ts", "target/t.test.ts", "lib/plain.ts"]

    def run_shard(self, shard: int, shards: int, screens_filter: str = "", files=None):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            app = root / "nsh"
            for name in (files if files is not None else self.FILES) + self.IGNORED:
                (app / name).parent.mkdir(parents=True, exist_ok=True)
                (app / name).write_text("")
            scripts = root / "scripts"
            scripts.mkdir()
            for name in ("nsh_screen_shards.py", "nsh_screen_test_times.json"):
                shutil.copy2(ROOT / "scripts" / name, scripts / name)
            stub = root / "bin" / "just"
            stub.parent.mkdir()
            stub.write_text('#!/bin/sh\necho "$2" >> "$RAN"\n')
            stub.chmod(0o755)
            ran = root / "ran"
            ran.write_text("")
            env = dict(os.environ, PATH=f"{stub.parent}{os.pathsep}{os.environ['PATH']}", RAN=str(ran),
                       SHARD=str(shard), SHARDS=str(shards), SCREENS_FILTER=screens_filter)
            result = subprocess.run(["bash", str(ROOT / "scripts/nsh_screen_tests.sh")], cwd=app, env=env,
                                    capture_output=True, text=True, check=False)
            return result, [line.removeprefix("./") for line in ran.read_text().splitlines()]

    def test_without_a_filter_every_file_runs_exactly_once(self):
        for shards in (1, 2, 3, 4):
            seen = []
            for shard in range(shards):
                result, ran = self.run_shard(shard, shards)
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                seen += ran
            self.assertEqual(sorted(seen), sorted(self.FILES))
            self.assertEqual(len(seen), len(set(seen)))

    def test_a_glob_or_a_folder_keeps_only_those_files(self):
        for screens_filter in ("screens/form/**", "screens/form/*", "screens/form", "screens/form/"):
            with self.subTest(filter=screens_filter):
                result, ran = self.run_shard(0, 1, screens_filter)
                self.assertEqual(result.returncode, 0, result.stdout)
                self.assertEqual(ran, ["screens/form/d.test.tsx", "screens/form/e.test.tsx"])
        _, ran = self.run_shard(0, 1, "a.test.ts")
        self.assertEqual(ran, ["a.test.ts"])
        seen = []
        for shard in range(3):
            result, ran = self.run_shard(shard, 3, "screens/**")
            self.assertEqual(result.returncode, 0, result.stdout)
            seen += ran
        self.assertEqual(sorted(seen), [name for name in sorted(self.FILES) if name.startswith("screens/")])

    def test_empty_results_fail_where_they_mean_a_mistake(self):
        result, _ = self.run_shard(0, 1, "screens/nothing/**")
        self.assertEqual(result.returncode, 1)
        self.assertIn("no test files match", result.stdout)
        # Two files over three shards: without a filter an empty shard is an error, with one it is not.
        result, _ = self.run_shard(0, 3, files=["a.test.ts", "b.test.ts"])
        self.assertEqual(result.returncode, 1)
        result, _ = self.run_shard(2, 3, "*.test.ts", files=["a.test.ts", "b.test.ts"])
        self.assertEqual(result.returncode, 0, result.stdout)
    def test_print_proofs_run_explicitly_on_the_linux_test_lane_with_safety_env(self):
        check = job(CI, "check")
        step = check.split("- name: Print proofs (page bounds and adjacent amounts)", 1)[1]
        step = step.split("\n    - name:", 1)[0]
        self.assertIn("if: ${{ success() && matrix.tests && runner.os == 'Linux' }}", step)
        for name in ("EBIR_TEST_ENV", "BIR_AUTH_BYPASS", "BIR_SFTP_DRY_RUN", "BUWIZ_NO_KEYCHAIN"):
            self.assertIn(f'{name}: "1"', step)
        self.assertIn("print_pdf_text_lines_stay_within_page_bounds", step)
        self.assertIn("adjacent_long_amounts_do_not_overlap_in_the_wide_continuation_table", step)
        self.assertIn("tee -a tmp/ci-test-logs/rust-tests.txt", step)
        self.assertIn('export BIR_PRINT_PROOF_BROWSER="$(command -v "$browser")"', step)
        self.assertIn("hosted ubuntu-22.04 image ships google-chrome", step)
        self.assertIn("one_passed='^test result: ok\\. 1 passed; 0 failed;'", step)
        self.assertIn('bounds_passed=$(grep -c "$one_passed" "$bounds_output" || true)', step)
        self.assertIn('overlap_passed=$(grep -c "$one_passed" "$overlap_output" || true)', step)
        self.assertIn('test "$bounds" -eq 0 -a "$overlap" -eq 0 -a "$bounds_passed" -eq 1 -a "$overlap_passed" -eq 1', step)


if __name__ == "__main__":
    unittest.main()
