"""Unit tests for scripts/e2e/compare_shots.py on tiny generated images.

Skipped whole-file when Pillow is absent: the scripts lane runs on machines without it
(`python -m unittest discover -s scripts/tests` must still exit 0 there)."""

import json
import os
import subprocess
import sys
import tempfile
import unittest
from datetime import date
from pathlib import Path
from unittest import mock

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "e2e"))

try:
    from PIL import Image
    import compare_shots
    HAVE_PIL = True
except ImportError:
    HAVE_PIL = False


def make_image(path, size=(8, 6), color=(10, 20, 30), changed=None):
    img = Image.new("RGB", size, color)
    if changed:
        img.putpixel(changed[0], changed[1])
    img.save(path)


if HAVE_PIL:
    BASE_ALLOWLIST = compare_shots.GRANDFATHERED_PROOFS_REPO_PATH
ALLOWLIST_BOOTSTRAP_CUTOFF = date(2026, 12, 14)


def allowlist_shrink_problems(current_entries, base_entries):
    """Added or widened allowlist entries in `current_entries`, relative to `base_entries`."""
    base_by_path = {}
    for entry in base_entries:
        path = entry.get("path")
        if isinstance(path, str):
            base_by_path[path] = entry
    problems = []
    seen = set()
    for entry in current_entries:
        path = entry.get("path")
        if not isinstance(path, str) or not path:
            problems.append("entry without a path")
            continue
        if path in seen:
            problems.append(f"{path}: duplicate entry")
        seen.add(path)
        base = base_by_path.get(path)
        if base is None:
            problems.append(f"{path}: added entry")
            continue
        for field in ("kind", "reason", "added", "evidence_folder"):
            if entry.get(field) != base.get(field):
                problems.append(f"{path}: changed {field}")
        extras = set(entry) - {"path", "kind", "reason", "added", "steps", "evidence_folder"}
        if extras:
            problems.append(f"{path}: unknown fields {sorted(extras)}")
        current_steps = {str(item) for item in entry.get("steps") or []}
        base_steps = {str(item) for item in base.get("steps") or []}
        if not current_steps.issubset(base_steps):
            problems.append(f"{path}: widened steps {sorted(current_steps - base_steps)}")
    return problems


def push_before():
    """The push event's previous commit, or None when the event has none."""
    if os.environ.get("GITHUB_EVENT_NAME") != "push":
        return None
    before = None
    event_path = os.environ.get("GITHUB_EVENT_PATH")
    if event_path:
        try:
            with open(event_path, encoding="utf-8") as fh:
                before = json.load(fh).get("before")
        except (OSError, json.JSONDecodeError, AttributeError):
            before = None
    if not isinstance(before, str) or not before or before == "0" * 40:
        return None
    return before


def allowlist_base_ref():
    """The base ref whose allowlist copy constrains this branch, or None when a push has no base."""
    explicit = os.environ.get("GRANDFATHERED_PROOFS_BASE_REF")
    if explicit:
        return explicit
    if os.environ.get("GITHUB_EVENT_NAME") == "push":
        if os.environ.get("GITHUB_REF_NAME", "").startswith("test/"):
            return "origin/main"
        return push_before()
    return "origin/" + (os.environ.get("GITHUB_BASE_REF") or "main")


def test_push_merge_base(repo, base_ref):
    """The main merge-base constraining a disposable test push, when it is available locally."""
    if os.environ.get("GRANDFATHERED_PROOFS_BASE_REF"):
        return None
    if os.environ.get("GITHUB_EVENT_NAME") != "push":
        return None
    if not os.environ.get("GITHUB_REF_NAME", "").startswith("test/"):
        return None
    merge_base = subprocess.run(["git", "merge-base", base_ref, "HEAD"], cwd=repo,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, check=False)
    if merge_base.returncode == 0 and merge_base.stdout.strip():
        return merge_base.stdout.strip().splitlines()[0]
    return ""


def base_allowlist_entries(repo, allowlist_path):
    """`(base entries, skip reason)` for the base branch's allowlist."""
    base_ref = allowlist_base_ref()
    if base_ref is None:
        return None, "this push has no previous commit to compare against"
    test_merge_base = test_push_merge_base(repo, base_ref)
    if test_merge_base == "":
        return None, f"test-push merge base with {base_ref} is unavailable"
    entries_ref = test_merge_base or base_ref
    ref = subprocess.run(["git", "rev-parse", "--verify", entries_ref], cwd=repo,
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, check=False)
    if ref.returncode != 0:
        return None, f"base ref {base_ref} is unavailable"
    shown = subprocess.run(["git", "show", f"{entries_ref}:{allowlist_path}"], cwd=repo,
                           stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, check=False)
    if shown.returncode != 0:
        return None, f"base ref {entries_ref} exists but has no {allowlist_path} yet"
    try:
        data = json.loads(shown.stdout)
    except json.JSONDecodeError:
        return [], None
    entries = data.get("entries") if isinstance(data, dict) else None
    return (entries if isinstance(entries, list) else []), None


def raw_first_parent(repo):
    """HEAD's first parent read from the commit object, even in a shallow checkout."""
    commit = subprocess.run(["git", "cat-file", "commit", "HEAD"], cwd=repo,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, check=False)
    if commit.returncode != 0:
        return None
    for line in commit.stdout.splitlines():
        if not line:
            break
        if line.startswith("parent "):
            return line.split(None, 1)[1].strip()
    return None


def allowlist_comparison_base(repo):
    """The exact push base or the pull branch merge-base, including GitHub's shallow merge checkout."""
    base_ref = allowlist_base_ref()
    if base_ref is None:
        return None
    if os.environ.get("GITHUB_EVENT_NAME") == "push":
        test_merge_base = test_push_merge_base(repo, base_ref)
        if test_merge_base is not None:
            return test_merge_base or None
        # The event's `before` is the exact comparison base. Diffing its tree with HEAD needs no
        # merge-base chain, which a shallow push checkout does not have when several commits land together.
        return base_ref
    merge_base = subprocess.run(["git", "merge-base", base_ref, "HEAD"], cwd=repo,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, check=False)
    if merge_base.returncode == 0 and merge_base.stdout.strip():
        return merge_base.stdout.strip().splitlines()[0]

    # CI checks out refs/pull/N/merge with depth 1 and then fetches the base ref with depth 1.
    # Both commits are shallow boundaries, so `merge-base` reports none even though the merge
    # commit object still carries the base commit as its first parent.
    resolved = subprocess.run(["git", "rev-parse", "--verify", base_ref], cwd=repo,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, check=False)
    first_parent = raw_first_parent(repo)
    if resolved.returncode == 0 and first_parent and first_parent == resolved.stdout.strip():
        return first_parent
    return None


def head_adds_allowlist(repo, allowlist_path):
    """Whether the tested head adds the allowlist relative to the base ref's merge-base."""
    comparison_base = allowlist_comparison_base(repo)
    if not comparison_base:
        return False
    diff = subprocess.run(["git", "diff", "--name-status", comparison_base, "HEAD", "--", allowlist_path],
                          cwd=repo, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, check=False)
    return diff.returncode == 0 and any(line.startswith("A") for line in diff.stdout.splitlines())


@unittest.skipUnless(HAVE_PIL, "Pillow not installed")
class GrandfatheredProofsListTests(unittest.TestCase):
    def test_the_allowlist_can_only_shrink_after_this_pr(self):
        repo = os.path.normpath(os.path.join(os.path.dirname(__file__), "..", ".."))
        path = os.path.join(repo, *BASE_ALLOWLIST.split("/"))
        with open(path, encoding="utf-8") as fh:
            data = json.load(fh)
        entries = data.get("entries")
        self.assertIsInstance(entries, list)
        for entry in entries:
            self.assertLessEqual(date.fromisoformat(entry.get("added", "9999-01-01")),
                                 ALLOWLIST_BOOTSTRAP_CUTOFF)
            entry_path = entry.get("path")
            self.assertIsInstance(entry_path, str)
            self.assertTrue(os.path.exists(os.path.join(repo, *entry_path.split("/"))), entry_path)
        base_entries, skip_reason = base_allowlist_entries(repo, BASE_ALLOWLIST)
        if base_entries is not None:
            self.assertEqual(allowlist_shrink_problems(entries, base_entries), [])
        elif head_adds_allowlist(repo, BASE_ALLOWLIST):
            print(f"SKIP base-copy comparison: {skip_reason}; this head carries the bootstrap copy")
            self.assertTrue(all(date.fromisoformat(entry.get("added", "9999-01-01"))
                                <= ALLOWLIST_BOOTSTRAP_CUTOFF for entry in entries))
        elif allowlist_base_ref() is None:
            print(f"SKIP base-copy comparison: {skip_reason}")
        else:
            self.fail(f"base-copy comparison cannot run: {skip_reason}")

    def git(self, cwd, *args):
        result = subprocess.run(["git", *args], cwd=cwd, stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE, text=True, check=False)
        if result.returncode != 0:
            self.fail(f"git {' '.join(args)} failed: {result.stderr.strip()}")
        return result.stdout.strip()

    def commit_repo_file(self, repo, repo_path, content, message):
        full = os.path.join(repo, *repo_path.split("/"))
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, "w", encoding="utf-8") as fh:
            fh.write(content)
        self.git(repo, "add", "--", repo_path)
        self.git(repo, "commit", "-qm", message)

    def make_allowlist_repo(self, repo, add_allowlist):
        self.git(repo, "init", "-q", "-b", "main")
        self.git(repo, "config", "user.name", "Proof Test")
        self.git(repo, "config", "user.email", "proof-user")
        self.commit_repo_file(repo, "base.txt", "base\n", "base")
        base = self.git(repo, "rev-parse", "HEAD")
        self.git(repo, "update-ref", "refs/remotes/origin/main", base)
        self.git(repo, "checkout", "-qb", "topic")
        if add_allowlist:
            self.commit_repo_file(repo, BASE_ALLOWLIST, '{"entries": []}\n', "add the allowlist")
        else:
            self.commit_repo_file(repo, "unrelated.txt", "unrelated\n", "change something else")

    def test_the_introduction_is_detected_when_the_base_lacks_the_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = os.path.join(tmp, "repo")
            os.mkdir(repo)
            self.make_allowlist_repo(repo, add_allowlist=True)
            with mock.patch.dict(os.environ, {"GRANDFATHERED_PROOFS_BASE_REF": "origin/main"}):
                base_entries, skip_reason = base_allowlist_entries(repo, BASE_ALLOWLIST)
                self.assertIsNone(base_entries)
                self.assertIn("has no", skip_reason)
                self.assertTrue(head_adds_allowlist(repo, BASE_ALLOWLIST))

    def test_a_missing_base_ref_is_not_an_introduction(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = os.path.join(tmp, "repo")
            os.mkdir(repo)
            self.make_allowlist_repo(repo, add_allowlist=True)
            with mock.patch.dict(os.environ, {"GRANDFATHERED_PROOFS_BASE_REF": "origin/missing"}):
                base_entries, skip_reason = base_allowlist_entries(repo, BASE_ALLOWLIST)
                self.assertIsNone(base_entries)
                self.assertIn("is unavailable", skip_reason)
                self.assertFalse(head_adds_allowlist(repo, BASE_ALLOWLIST))

    def test_a_diff_without_the_allowlist_is_not_an_introduction(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = os.path.join(tmp, "repo")
            os.mkdir(repo)
            self.make_allowlist_repo(repo, add_allowlist=False)
            with mock.patch.dict(os.environ, {"GRANDFATHERED_PROOFS_BASE_REF": "origin/main"}):
                base_entries, skip_reason = base_allowlist_entries(repo, BASE_ALLOWLIST)
                self.assertIsNone(base_entries)
                self.assertIn("has no", skip_reason)
                self.assertFalse(head_adds_allowlist(repo, BASE_ALLOWLIST))

    def test_a_push_compares_against_the_previous_commit(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = os.path.join(tmp, "repo")
            os.mkdir(repo)
            self.git(repo, "init", "-q", "-b", "main")
            self.git(repo, "config", "user.name", "Proof Test")
            self.git(repo, "config", "user.email", "proof-user")
            base_entry = {"path": "docs/proof/old", "kind": "folder", "reason": "real gap",
                          "added": "2026-12-14", "steps": ["s1"]}
            self.commit_repo_file(repo, BASE_ALLOWLIST, json.dumps({"entries": [base_entry]}) + "\n", "base allowlist")
            before = self.git(repo, "rev-parse", "HEAD")
            self.commit_repo_file(repo, BASE_ALLOWLIST, '{"entries": []}\n', "shrink the allowlist")
            self.commit_repo_file(repo, "later.txt", "later\n", "a second pushed commit")
            event = os.path.join(tmp, "event.json")
            with open(event, "w", encoding="utf-8") as fh:
                json.dump({"before": before}, fh)
            env = {
                "GITHUB_EVENT_NAME": "push",
                "GITHUB_EVENT_PATH": event,
                "GITHUB_REF_NAME": "main",
                "GITHUB_BASE_REF": "",
            }
            with mock.patch.dict(os.environ, env):
                os.environ.pop("GRANDFATHERED_PROOFS_BASE_REF", None)
                self.assertEqual(allowlist_base_ref(), before)
                base_entries, skip_reason = base_allowlist_entries(repo, BASE_ALLOWLIST)
                self.assertIsNone(skip_reason)
                self.assertEqual(base_entries, [base_entry])
                self.assertEqual(allowlist_comparison_base(repo), before)
                self.assertFalse(head_adds_allowlist(repo, BASE_ALLOWLIST))

    def test_a_push_without_a_previous_commit_has_no_comparison_base(self):
        with tempfile.TemporaryDirectory() as tmp:
            event = os.path.join(tmp, "event.json")
            with open(event, "w", encoding="utf-8") as fh:
                json.dump({"before": "0" * 40}, fh)
            env = {
                "GITHUB_EVENT_NAME": "push",
                "GITHUB_EVENT_PATH": event,
                "GITHUB_REF_NAME": "main",
                "GITHUB_BASE_REF": "",
            }
            with mock.patch.dict(os.environ, env):
                os.environ.pop("GRANDFATHERED_PROOFS_BASE_REF", None)
                self.assertIsNone(allowlist_base_ref())
                base_entries, skip_reason = base_allowlist_entries(tmp, BASE_ALLOWLIST)
                self.assertIsNone(base_entries)
                self.assertIn("no previous commit", skip_reason)

    def make_test_push_repo(self, repo):
        """A main baseline plus a test-branch candidate carrying one added allowlist entry."""
        self.git(repo, "init", "-q", "-b", "main")
        self.git(repo, "config", "user.name", "Proof Test")
        self.git(repo, "config", "user.email", "proof-user")
        base_entry = {"path": "docs/proof/old", "kind": "folder", "reason": "real gap",
                      "added": "2026-12-14", "steps": ["s1"]}
        added_entry = {"path": "docs/proof/new", "kind": "folder", "reason": "candidate gap",
                       "added": "2026-12-14", "steps": ["s2"]}
        self.commit_repo_file(repo, BASE_ALLOWLIST, json.dumps({"entries": [base_entry]}) + "\n", "base allowlist")
        base = self.git(repo, "rev-parse", "HEAD")
        self.git(repo, "update-ref", "refs/remotes/origin/main", base)
        self.git(repo, "checkout", "-qb", "test/linux/fix-main-green")
        self.commit_repo_file(
            repo,
            BASE_ALLOWLIST,
            json.dumps({"entries": [base_entry, added_entry]}) + "\n",
            "candidate allowlist",
        )
        candidate = self.git(repo, "rev-parse", "HEAD")
        return base_entry, added_entry, candidate

    def test_a_fresh_test_push_compares_against_main(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = os.path.join(tmp, "repo")
            os.mkdir(repo)
            base_entry, added_entry, _candidate = self.make_test_push_repo(repo)
            event = os.path.join(tmp, "event.json")
            with open(event, "w", encoding="utf-8") as fh:
                json.dump({"before": "0" * 40}, fh)
            env = {
                "GITHUB_EVENT_NAME": "push",
                "GITHUB_EVENT_PATH": event,
                "GITHUB_REF_NAME": "test/linux/fix-main-green",
                "GITHUB_BASE_REF": "",
            }
            with mock.patch.dict(os.environ, env):
                os.environ.pop("GRANDFATHERED_PROOFS_BASE_REF", None)
                self.assertEqual(allowlist_base_ref(), "origin/main")
                base_entries, skip_reason = base_allowlist_entries(repo, BASE_ALLOWLIST)
                self.assertIsNone(skip_reason)
                self.assertEqual(base_entries, [base_entry])
                with open(os.path.join(repo, *BASE_ALLOWLIST.split("/")), encoding="utf-8") as fh:
                    current_entries = json.load(fh)["entries"]
                self.assertIn("docs/proof/new: added entry",
                              allowlist_shrink_problems(current_entries, base_entries))

    def test_a_followup_test_push_still_compares_against_main(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = os.path.join(tmp, "repo")
            os.mkdir(repo)
            base_entry, added_entry, candidate = self.make_test_push_repo(repo)
            self.commit_repo_file(repo, "followup.txt", "followup\n", "an unrelated follow-up")
            event = os.path.join(tmp, "event.json")
            with open(event, "w", encoding="utf-8") as fh:
                json.dump({"before": candidate}, fh)
            env = {
                "GITHUB_EVENT_NAME": "push",
                "GITHUB_EVENT_PATH": event,
                "GITHUB_REF_NAME": "test/linux/fix-main-green",
                "GITHUB_BASE_REF": "",
            }
            with mock.patch.dict(os.environ, env):
                os.environ.pop("GRANDFATHERED_PROOFS_BASE_REF", None)
                self.assertEqual(allowlist_base_ref(), "origin/main")
                self.assertNotEqual(allowlist_base_ref(), candidate)
                base_entries, skip_reason = base_allowlist_entries(repo, BASE_ALLOWLIST)
                self.assertIsNone(skip_reason)
                self.assertEqual(base_entries, [base_entry])
                with open(os.path.join(repo, *BASE_ALLOWLIST.split("/")), encoding="utf-8") as fh:
                    current_entries = json.load(fh)["entries"]
                self.assertIn("docs/proof/new: added entry",
                              allowlist_shrink_problems(current_entries, base_entries))

    def test_a_test_push_compares_against_the_main_merge_base(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = os.path.join(tmp, "repo")
            os.mkdir(repo)
            self.git(repo, "init", "-q", "-b", "main")
            self.git(repo, "config", "user.name", "Proof Test")
            self.git(repo, "config", "user.email", "proof-user")
            base_entry = {"path": "docs/proof/old", "kind": "folder", "reason": "real gap",
                          "added": "2026-12-14", "steps": ["s1"]}
            self.commit_repo_file(repo, BASE_ALLOWLIST, json.dumps({"entries": [base_entry]}) + "\n", "base allowlist")
            merge_base = self.git(repo, "rev-parse", "HEAD")
            self.git(repo, "checkout", "-qb", "test/linux/old-branch")
            self.commit_repo_file(repo, "branch.txt", "branch\n", "an unrelated branch change")
            self.git(repo, "checkout", "-q", "main")
            self.commit_repo_file(repo, BASE_ALLOWLIST, '{"entries": []}\n', "main removes the exemption")
            main_tip = self.git(repo, "rev-parse", "HEAD")
            self.git(repo, "update-ref", "refs/remotes/origin/main", main_tip)
            self.git(repo, "checkout", "-q", "test/linux/old-branch")
            event = os.path.join(tmp, "event.json")
            with open(event, "w", encoding="utf-8") as fh:
                json.dump({"before": "0" * 40}, fh)
            env = {
                "GITHUB_EVENT_NAME": "push",
                "GITHUB_EVENT_PATH": event,
                "GITHUB_REF_NAME": "test/linux/old-branch",
                "GITHUB_BASE_REF": "",
            }
            with mock.patch.dict(os.environ, env):
                os.environ.pop("GRANDFATHERED_PROOFS_BASE_REF", None)
                base_entries, skip_reason = base_allowlist_entries(repo, BASE_ALLOWLIST)
                self.assertIsNone(skip_reason)
                self.assertEqual(base_entries, [base_entry])
                self.assertEqual(allowlist_comparison_base(repo), merge_base)
                with open(os.path.join(repo, *BASE_ALLOWLIST.split("/")), encoding="utf-8") as fh:
                    current_entries = json.load(fh)["entries"]
                self.assertEqual(allowlist_shrink_problems(current_entries, base_entries), [])

    def test_the_introduction_is_detected_in_a_shallow_pull_merge_checkout(self):
        with tempfile.TemporaryDirectory() as tmp:
            remote = os.path.join(tmp, "remote")
            clone = os.path.join(tmp, "clone")
            os.mkdir(remote)
            self.make_allowlist_repo(remote, add_allowlist=True)
            self.git(remote, "checkout", "-q", "main")
            self.git(remote, "merge", "--no-ff", "--no-edit", "topic")
            merge_head = self.git(remote, "rev-parse", "HEAD")
            self.git(remote, "branch", "pull-merge", merge_head)
            self.git(remote, "reset", "-q", "--hard", "refs/remotes/origin/main")

            self.git(tmp, "clone", "-q", "--depth=1", "--no-checkout", Path(remote).resolve().as_uri(), clone)
            self.git(clone, "fetch", "-q", "--depth=1", "origin", "+refs/heads/pull-merge:refs/remotes/pull/merge")
            self.git(clone, "checkout", "-q", "refs/remotes/pull/merge")
            self.git(clone, "fetch", "-q", "--depth=1", "origin", "+refs/heads/main:refs/remotes/origin/main")
            with mock.patch.dict(os.environ, {"GRANDFATHERED_PROOFS_BASE_REF": "origin/main"}):
                self.assertTrue(head_adds_allowlist(clone, BASE_ALLOWLIST))

    def test_the_shrink_check_rejects_added_entries(self):
        entry = {"path": "docs/proof/new", "kind": "folder", "reason": "real gap",
                 "added": "2026-12-14", "steps": ["s1"]}
        self.assertIn("docs/proof/new: added entry", allowlist_shrink_problems([entry], []))

    def test_the_shrink_check_rejects_widened_steps_and_allows_removal(self):
        base = {"path": "docs/proof/old", "kind": "folder", "reason": "recipe drift",
                "added": "2026-12-14", "steps": ["s1", "s2"]}
        narrowed = dict(base, steps=["s2"])
        self.assertEqual(allowlist_shrink_problems([narrowed], [base]), [])
        widened = dict(base, steps=["s1", "s3"])
        problems = allowlist_shrink_problems([widened], [base])
        self.assertTrue(any("widened steps" in problem and "s3" in problem for problem in problems))


@unittest.skipUnless(HAVE_PIL, "Pillow not installed")
class CompareShotsTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.a = os.path.join(self.tmp, "run-a")
        self.b = os.path.join(self.tmp, "run-b")
        for run in (self.a, self.b):
            os.makedirs(os.path.join(run, "01-recipe"))
            with open(os.path.join(run, "report.json"), "w", encoding="utf-8") as fh:
                json.dump({"recipes": []}, fh)

    def test_identical_pair(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"))
        result = compare_shots.compare_runs(self.a, self.b)
        self.assertTrue(result["rows"][0]["identical"])
        self.assertEqual(result["rows"][0]["diff_pixels"], 0)

    def test_one_pixel_differs_with_box(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((3, 2), (99, 0, 0)))
        row = compare_shots.compare_runs(self.a, self.b)["rows"][0]
        self.assertFalse(row["identical"])
        self.assertEqual(row["diff_pixels"], 1)
        self.assertEqual(row["bbox"], [3, 2, 4, 3])

    def test_single_channel_small_change_counts(self):
        # luminance of (10,20,30) vs (10,20,34) rounds to equal on some weights: any-band must still count it
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((3, 2), (10, 20, 34)))
        row = compare_shots.compare_runs(self.a, self.b)["rows"][0]
        self.assertFalse(row["identical"])
        self.assertEqual(row["diff_pixels"], 1)

    def test_size_difference(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"), size=(8, 6))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), size=(9, 6))
        self.assertFalse(compare_shots.compare_runs(self.a, self.b)["rows"][0]["same_size"])

    def test_mask_top_ignores_top_rows(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((0, 0), (99, 0, 0)))
        self.assertTrue(compare_shots.compare_runs(self.a, self.b, mask_top=2)["rows"][0]["identical"])
        self.assertFalse(compare_shots.compare_runs(self.a, self.b)["rows"][0]["identical"])

    def test_mask_bottom_ignores_bottom_rows(self):
        size = (8, 6)
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"), size=size)
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), size=size, changed=((0, 5), (99, 0, 0)))
        self.assertTrue(compare_shots.compare_runs(self.a, self.b, mask_bottom=2)["rows"][0]["identical"])
        self.assertFalse(compare_shots.compare_runs(self.a, self.b)["rows"][0]["identical"])

    def test_only_in_one_run(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        os.makedirs(os.path.join(self.b, "02-other"))
        make_image(os.path.join(self.b, "02-other", "001-s1.png"))
        result = compare_shots.compare_runs(self.a, self.b)
        self.assertEqual(len(result["only_before"]), 1)
        self.assertEqual(len(result["only_after"]), 1)

    def test_side_by_side_written_for_differing_pair(self):
        out = os.path.join(self.tmp, "out")
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        compare_shots.compare_runs(self.a, self.b, out)
        written = os.path.join(out, "01-recipe_001-s1.png")
        self.assertTrue(os.path.isfile(written))
        with Image.open(written) as image:
            self.assertEqual(image.size, (8 * 2 + 8, 6))
        self.assertTrue(os.path.isfile(os.path.join(out, "compare.json")))

    def test_slice_subfolders_do_not_collide_and_failure_png_skipped(self):
        for run in (self.a, self.b):
            for slice_dir in ("slice-1-shots", "slice-2-shots"):
                os.makedirs(os.path.join(run, "01-recipe", slice_dir))
                make_image(os.path.join(run, "01-recipe", slice_dir, "001-s1.png"))
            make_image(os.path.join(run, "01-recipe", "failure.png"), changed=((0, 0), (200, 0, 0)))
        result = compare_shots.compare_runs(self.a, self.b)
        keys = [row["pair"] for row in result["rows"]]
        self.assertEqual(len(keys), 2)
        self.assertTrue(all("failure" not in key for key in keys))

    def test_main_exit_codes_and_out_refusal(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        self.assertEqual(compare_shots.main([self.a, self.b]), 1)
        self.assertEqual(compare_shots.main([self.a, self.b, "--allow-diff"]), 0)
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"))
        self.assertEqual(compare_shots.main([self.a, self.b]), 0)
        with self.assertRaises(SystemExit) as raised:
            compare_shots.main([self.a, self.b, "--out", os.path.join(self.a, "out")])
        self.assertNotEqual(raised.exception.code, 0)

    def test_proof_mode_fails_a_pixel_identical_declared_pair_naming_both_files(self):
        pair = "01-recipe/001-s1.png"
        before = os.path.join(self.a, "01-recipe", "001-s1.png")
        after = os.path.join(self.b, "01-recipe", "001-s1.png")
        make_image(before)
        make_image(after)
        result = compare_shots.compare_runs(self.a, self.b, proof=[pair])
        self.assertEqual(len(result["proof_problems"]), 1)
        problem = result["proof_problems"][0]
        self.assertIn(before, problem)
        self.assertIn(after, problem)
        self.assertIn("pixel-identical", problem)
        self.assertEqual(compare_shots.main([self.a, self.b, "--proof", pair, "--allow-diff"]), 1)

    def test_proof_mode_uses_pixels_not_bytes(self):
        pair = "01-recipe/001-s1.png"
        before = os.path.join(self.a, "01-recipe", "001-s1.png")
        after = os.path.join(self.b, "01-recipe", "001-s1.png")
        make_image(before)
        make_image(after)
        with open(after, "ab") as fh:
            fh.write(b"different bytes, same decodable prefix")
        result = compare_shots.compare_runs(self.a, self.b, proof=[pair])
        self.assertEqual(len(result["proof_problems"]), 1)
        self.assertIn("pixel-identical", result["proof_problems"][0])

    def test_proof_mode_allows_a_visual_difference(self):
        pair = "01-recipe/001-s1.png"
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        self.assertEqual(compare_shots.compare_runs(self.a, self.b, proof=[pair])["proof_problems"], [])
        self.assertEqual(compare_shots.main([self.a, self.b, "--proof", pair]), 0)

    def test_proof_mode_accepts_a_recipe_folder_as_the_declaration(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        result = compare_shots.compare_runs(self.a, self.b, proof=["01-recipe"])
        self.assertEqual(result["proof_problems"], [])

    def test_proof_mode_ignores_undeclared_identical_and_one_sided_shots(self):
        pair = "01-recipe/001-s1.png"
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        for run in (self.a, self.b):
            os.makedirs(os.path.join(run, "02-untouched"))
            make_image(os.path.join(run, "02-untouched", "001-s1.png"))
        make_image(os.path.join(self.a, "01-recipe", "002-only-before.png"))
        result = compare_shots.compare_runs(self.a, self.b, proof=[pair])
        self.assertEqual(result["proof_problems"], [])
        self.assertEqual(compare_shots.main([self.a, self.b, "--proof", pair]), 0)

    def test_proof_mode_fails_a_declared_pair_missing_from_one_run(self):
        pair = "01-recipe/001-s1.png"
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        os.makedirs(os.path.join(self.b, "02-other"))
        make_image(os.path.join(self.b, "02-other", "001-s1.png"))
        result = compare_shots.compare_runs(self.a, self.b, proof=[pair])
        self.assertEqual(len(result["proof_problems"]), 1)
        self.assertIn("missing from the after run", result["proof_problems"][0])

    def test_proof_mode_fails_an_unreadable_declared_capture(self):
        pair = "01-recipe/001-s1.png"
        with open(os.path.join(self.a, "01-recipe", "001-s1.png"), "wb") as fh:
            fh.write(b"")
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"))
        result = compare_shots.compare_runs(self.a, self.b, proof=[pair])
        self.assertEqual(len(result["proof_problems"]), 1)
        self.assertIn("missing or unreadable", result["proof_problems"][0])
        self.assertEqual(compare_shots.main([self.a, self.b, "--proof", pair]), 1)

    def test_proof_mode_escalates_a_runner_capture_warning_for_a_declared_pair(self):
        pair = "01-recipe/001-s1.png"
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        report = {"recipes": [{"capture_warnings": [
            {"capture": pair, "warning": "capture is 1150x750 px, not its window's logical 1440x900"}]}]}
        for root in (self.a, self.b):
            with open(os.path.join(root, "report.json"), "w", encoding="utf-8") as fh:
                json.dump(report, fh)
        result = compare_shots.compare_runs(self.a, self.b, proof=[pair])
        self.assertEqual(len(result["proof_problems"]), 2)
        self.assertTrue(any("capture warning in the before run" in p for p in result["proof_problems"]))
        self.assertTrue(any("capture warning in the after run" in p for p in result["proof_problems"]))

    def test_proof_mode_escalates_a_pathless_missing_capture_warning_in_a_declared_folder(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        report = {"recipes": [{"name": "recipe", "capture_warnings": [
            {"step": "s2", "capture": None, "warning": "capture is missing"}]}]}
        for root in (self.a, self.b):
            with open(os.path.join(root, "report.json"), "w", encoding="utf-8") as fh:
                json.dump(report, fh)
        result = compare_shots.compare_runs(self.a, self.b, proof=["01-recipe"])
        self.assertEqual(len(result["proof_problems"]), 2)
        self.assertTrue(any("01-recipe: capture warning in the before run" in p
                            for p in result["proof_problems"]))
        self.assertTrue(any("01-recipe: capture warning in the after run" in p
                            for p in result["proof_problems"]))
        self.assertEqual(compare_shots.main([self.a, self.b, "--proof", "01-recipe"]), 1)

    def test_a_grandfathered_capture_warning_reports_and_passes(self):
        repo = os.path.join(self.tmp, "repo")
        before = os.path.join(repo, "docs", "proof", "listed-run")
        after = os.path.join(self.tmp, "after-listed-run")
        for run in (before, after):
            os.makedirs(os.path.join(run, "01-recipe"))
        make_image(os.path.join(before, "01-recipe", "001-s1.png"))
        make_image(os.path.join(after, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        warning_report = {"recipes": [{"name": "recipe", "evidence_folder": "01-recipe", "capture_warnings": [
            {"step": "s2", "capture": None, "warning": "capture is missing"}]}]}
        with open(os.path.join(before, "report.json"), "w", encoding="utf-8") as fh:
            json.dump(warning_report, fh)
        with open(os.path.join(after, "report.json"), "w", encoding="utf-8") as fh:
            json.dump({"recipes": []}, fh)
        entry = {"path": "docs/proof/listed-run/01-recipe", "kind": "folder", "reason": "recipe drift",
                 "steps": ["s2"]}
        with mock.patch.object(compare_shots, "REPO_ROOT", repo):
            strict = compare_shots.compare_runs(before, after, proof=["01-recipe"], grandfathered=[])
            self.assertEqual(len(strict["proof_problems"]), 1)
            wrong_step = compare_shots.compare_runs(before, after, proof=["01-recipe"],
                                                    grandfathered=[dict(entry, steps=["s3"])])
            self.assertEqual(len(wrong_step["proof_problems"]), 1)
            result = compare_shots.compare_runs(before, after, proof=["01-recipe"], grandfathered=[entry])
        self.assertEqual(result["proof_problems"], [])
        self.assertEqual(result["proof_notes"], ["docs/proof/listed-run/01-recipe: grandfathered: recipe drift"])

    def test_a_step_grandfather_accepts_a_direct_child_path_keyed_warning(self):
        repo = os.path.join(self.tmp, "repo")
        before = os.path.join(repo, "docs", "proof", "listed-run")
        after = os.path.join(self.tmp, "after-listed-run-path-keyed")
        for run in (before, after):
            os.makedirs(os.path.join(run, "01-recipe"))
        make_image(os.path.join(before, "01-recipe", "001-s1.png"))
        make_image(os.path.join(after, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        warning_report = {"recipes": [{"name": "recipe", "evidence_folder": "01-recipe", "capture_warnings": [
            {"step": "s2", "capture": "01-recipe/001-s2.png", "warning": "capture is missing"}]}]}
        with open(os.path.join(before, "report.json"), "w", encoding="utf-8") as fh:
            json.dump(warning_report, fh)
        with open(os.path.join(after, "report.json"), "w", encoding="utf-8") as fh:
            json.dump({"recipes": []}, fh)
        entry = {"path": "docs/proof/listed-run/01-recipe", "kind": "folder", "reason": "recipe drift",
                 "steps": ["s2"]}
        with mock.patch.object(compare_shots, "REPO_ROOT", repo):
            strict = compare_shots.compare_runs(before, after, proof=["01-recipe"], grandfathered=[])
            self.assertEqual(len(strict["proof_problems"]), 1)
            result = compare_shots.compare_runs(before, after, proof=["01-recipe"], grandfathered=[entry])
        self.assertEqual(result["proof_problems"], [])
        self.assertEqual(result["proof_notes"], ["docs/proof/listed-run/01-recipe: grandfathered: recipe drift"])

    def test_a_step_grandfather_refuses_a_grandchild_path_keyed_warning(self):
        repo = os.path.join(self.tmp, "repo")
        before = os.path.join(repo, "docs", "proof", "listed-run")
        after = os.path.join(self.tmp, "after-listed-run-grandchild")
        for run in (before, after):
            os.makedirs(os.path.join(run, "01-recipe"))
        make_image(os.path.join(before, "01-recipe", "001-s1.png"))
        make_image(os.path.join(after, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        warning_report = {"recipes": [{"name": "recipe", "evidence_folder": "01-recipe", "capture_warnings": [
            {"step": "s2", "capture": "01-recipe/rerun/001-s2.png", "warning": "capture is missing"}]}]}
        with open(os.path.join(before, "report.json"), "w", encoding="utf-8") as fh:
            json.dump(warning_report, fh)
        with open(os.path.join(after, "report.json"), "w", encoding="utf-8") as fh:
            json.dump({"recipes": []}, fh)
        entry = {"path": "docs/proof/listed-run/01-recipe", "kind": "folder", "reason": "recipe drift",
                 "steps": ["s2"]}
        with mock.patch.object(compare_shots, "REPO_ROOT", repo):
            result = compare_shots.compare_runs(before, after, proof=["01-recipe"], grandfathered=[entry])
        self.assertEqual(len(result["proof_problems"]), 1)
        self.assertIn("capture warning", result["proof_problems"][0])
        self.assertEqual(result["proof_notes"], [])

    def test_a_step_grandfather_does_not_cover_a_new_run_in_a_subfolder(self):
        repo = os.path.join(self.tmp, "repo")
        before = os.path.join(repo, "docs", "proof", "listed-run")
        after = os.path.join(self.tmp, "after-listed-run-subfolder")
        for run in (before, after):
            os.makedirs(os.path.join(run, "01-recipe", "rerun"))
        make_image(os.path.join(before, "01-recipe", "rerun", "001-s1.png"))
        make_image(os.path.join(after, "01-recipe", "rerun", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        warning_report = {"recipes": [{"name": "recipe", "evidence_folder": "01-recipe/rerun", "capture_warnings": [
            {"step": "s2", "capture": None, "warning": "capture is missing"}]}]}
        with open(os.path.join(before, "report.json"), "w", encoding="utf-8") as fh:
            json.dump(warning_report, fh)
        with open(os.path.join(after, "report.json"), "w", encoding="utf-8") as fh:
            json.dump({"recipes": []}, fh)
        entry = {"path": "docs/proof/listed-run/01-recipe", "kind": "folder", "reason": "recipe drift",
                 "steps": ["s2"]}
        with mock.patch.object(compare_shots, "REPO_ROOT", repo):
            result = compare_shots.compare_runs(before, after, proof=["01-recipe/rerun"], grandfathered=[entry])
        self.assertEqual(len(result["proof_problems"]), 1)
        self.assertIn("capture warning", result["proof_problems"][0])
        self.assertEqual(result["proof_notes"], [])

    def test_a_grandfathered_artifact_uses_its_recorded_evidence_folder(self):
        repo = os.path.join(self.tmp, "repo")
        before = os.path.join(repo, "docs", "proof", "artifact-proof")
        after = os.path.join(self.tmp, "after-artifact-proof")
        for run in (before, after):
            os.makedirs(os.path.join(run, "04-thing"))
        make_image(os.path.join(before, "04-thing", "001-s1.png"))
        make_image(os.path.join(after, "04-thing", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        warning_report = {"recipes": [{"name": "thing", "evidence_folder": "04-thing", "capture_warnings": [
            {"step": "s15", "capture": None, "warning": "capture is missing"}]}]}
        with open(os.path.join(before, "report.json"), "w", encoding="utf-8") as fh:
            json.dump(warning_report, fh)
        with open(os.path.join(after, "report.json"), "w", encoding="utf-8") as fh:
            json.dump({"recipes": []}, fh)
        entry = {"path": "docs/proof/artifact-proof/after-receipt.json", "kind": "artifact",
                 "reason": "recipe drift", "steps": ["s15"], "evidence_folder": "04-thing"}
        with mock.patch.object(compare_shots, "REPO_ROOT", repo):
            strict = compare_shots.compare_runs(before, after, proof=["04-thing"], grandfathered=[])
            self.assertEqual(len(strict["proof_problems"]), 1)
            result = compare_shots.compare_runs(before, after, proof=["04-thing"], grandfathered=[entry])
        self.assertEqual(result["proof_problems"], [])
        self.assertEqual(result["proof_notes"],
                         ["docs/proof/artifact-proof/after-receipt.json: grandfathered: recipe drift"])

    def test_a_grandfathered_artifact_accepts_only_the_evidence_root_and_direct_children(self):
        repo = os.path.join(self.tmp, "repo")
        before = os.path.join(repo, "docs", "proof", "artifact-proof")
        after = os.path.join(self.tmp, "after-artifact-proof-paths")
        for run in (before, after):
            os.makedirs(os.path.join(run, "04-thing"))
        make_image(os.path.join(before, "04-thing", "001-s1.png"))
        make_image(os.path.join(after, "04-thing", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        with open(os.path.join(after, "report.json"), "w", encoding="utf-8") as fh:
            json.dump({"recipes": []}, fh)
        entry = {"path": "docs/proof/artifact-proof/after-receipt.json", "kind": "artifact",
                 "reason": "recipe drift", "steps": ["s15"], "evidence_folder": "04-thing"}

        def write_warning(capture):
            warning_report = {"recipes": [{"name": "thing", "evidence_folder": "04-thing", "capture_warnings": [
                {"step": "s15", "capture": capture, "warning": "capture is missing"}]}]}
            with open(os.path.join(before, "report.json"), "w", encoding="utf-8") as fh:
                json.dump(warning_report, fh)

        with mock.patch.object(compare_shots, "REPO_ROOT", repo):
            write_warning("04-thing/001-s15.png")
            result = compare_shots.compare_runs(before, after, proof=["04-thing"], grandfathered=[entry])
            self.assertEqual(result["proof_problems"], [])
            self.assertEqual(result["proof_notes"],
                             ["docs/proof/artifact-proof/after-receipt.json: grandfathered: recipe drift"])

            write_warning("04-thing/rerun/001-s15.png")
            result = compare_shots.compare_runs(before, after, proof=["04-thing"], grandfathered=[entry])
            self.assertEqual(len(result["proof_problems"]), 1)
            self.assertIn("capture warning", result["proof_problems"][0])
            self.assertEqual(result["proof_notes"], [])

    def test_a_grandfathered_missing_report_reports_and_passes(self):
        repo = os.path.join(self.tmp, "repo")
        before = os.path.join(repo, "docs", "proof", "no-report-run")
        after = os.path.join(self.tmp, "after-no-report-run")
        for run in (before, after):
            os.makedirs(os.path.join(run, "01-recipe"))
        make_image(os.path.join(before, "01-recipe", "001-s1.png"))
        make_image(os.path.join(after, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        with open(os.path.join(after, "report.json"), "w", encoding="utf-8") as fh:
            json.dump({"recipes": []}, fh)
        entry = {"path": "docs/proof/no-report-run", "kind": "folder", "reason": "no report.json"}
        with mock.patch.object(compare_shots, "REPO_ROOT", repo):
            strict = compare_shots.compare_runs(before, after, proof=["01-recipe"], grandfathered=[])
            self.assertEqual(len(strict["proof_problems"]), 1)
            result = compare_shots.compare_runs(before, after, proof=["01-recipe"], grandfathered=[entry])
        self.assertEqual(result["proof_problems"], [])
        self.assertEqual(result["proof_notes"], ["docs/proof/no-report-run: grandfathered: no report.json"])

    def test_a_no_report_grandfather_does_not_exempt_a_corrupt_report(self):
        repo = os.path.join(self.tmp, "repo")
        before = os.path.join(repo, "docs", "proof", "no-report-run")
        after = os.path.join(self.tmp, "after-no-report-run-corrupt")
        for run in (before, after):
            os.makedirs(os.path.join(run, "01-recipe"))
        make_image(os.path.join(before, "01-recipe", "001-s1.png"))
        make_image(os.path.join(after, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        with open(os.path.join(before, "report.json"), "w", encoding="utf-8") as fh:
            fh.write("not json")
        with open(os.path.join(after, "report.json"), "w", encoding="utf-8") as fh:
            json.dump({"recipes": []}, fh)
        entry = {"path": "docs/proof/no-report-run", "kind": "folder", "reason": "no report.json"}
        with mock.patch.object(compare_shots, "REPO_ROOT", repo):
            result = compare_shots.compare_runs(before, after, proof=["01-recipe"], grandfathered=[entry])
        self.assertEqual(len(result["proof_problems"]), 1)
        self.assertIn("report.json is missing or unreadable", result["proof_problems"][0])
        self.assertEqual(result["proof_notes"], [])

    def test_a_no_report_grandfather_never_exempts_capture_warnings(self):
        repo = os.path.join(self.tmp, "repo")
        before = os.path.join(repo, "docs", "proof", "734", "windows")
        after = os.path.join(self.tmp, "after-734-windows")
        for run in (before, after):
            os.makedirs(os.path.join(run, "01-recipe"))
        make_image(os.path.join(before, "01-recipe", "001-s1.png"))
        make_image(os.path.join(after, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        warning_report = {"target": "windows", "recipes": [
            {"name": "recipe", "evidence_folder": "01-recipe", "capture_warnings": [
                {"step": "s2", "capture": None, "warning": "capture is missing"}]}]}
        for run in (before, after):
            with open(os.path.join(run, "report.json"), "w", encoding="utf-8") as fh:
                json.dump(warning_report if run == before else {"recipes": []}, fh)
        entry = {"path": "docs/proof/734/windows", "kind": "folder", "reason": "no report.json"}
        with mock.patch.object(compare_shots, "REPO_ROOT", repo):
            result = compare_shots.compare_runs(before, after, proof=["01-recipe"], grandfathered=[entry])
        self.assertEqual(len(result["proof_problems"]), 1)
        self.assertIn("capture warning", result["proof_problems"][0])
        self.assertEqual(result["proof_notes"], [])

    def test_a_new_run_beneath_a_no_report_prefix_keeps_missing_captures_strict(self):
        repo = os.path.join(self.tmp, "repo")
        before = os.path.join(repo, "docs", "proof", "531", "android", "new-run")
        after = os.path.join(self.tmp, "after-android-new-run")
        for run in (before, after):
            os.makedirs(os.path.join(run, "01-recipe"))
        make_image(os.path.join(before, "01-recipe", "001-s1.png"))
        make_image(os.path.join(after, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        warning_report = {"target": "android", "recipes": [
            {"name": "recipe", "evidence_folder": "01-recipe", "capture_warnings": [
                {"step": "s3", "capture": None, "warning": "capture is missing"}]}]}
        for run in (before, after):
            with open(os.path.join(run, "report.json"), "w", encoding="utf-8") as fh:
                json.dump(warning_report if run == before else {"recipes": []}, fh)
        entry = {"path": "docs/proof/531/android", "kind": "folder", "reason": "no report.json"}
        with mock.patch.object(compare_shots, "REPO_ROOT", repo):
            result = compare_shots.compare_runs(before, after, proof=["01-recipe"], grandfathered=[entry])
        self.assertEqual(len(result["proof_problems"]), 1)
        self.assertIn("capture warning", result["proof_problems"][0])
        self.assertEqual(result["proof_notes"], [])

    def test_proof_mode_missing_or_corrupt_report_fails(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        for run in (self.a, self.b):
            os.remove(os.path.join(run, "report.json"))
        result = compare_shots.compare_runs(self.a, self.b, proof=["01-recipe"])
        self.assertEqual(len(result["proof_problems"]), 2)
        self.assertTrue(any("before run" in p and "report.json is missing or unreadable" in p
                            for p in result["proof_problems"]))
        self.assertTrue(any("after run" in p and "report.json is missing or unreadable" in p
                            for p in result["proof_problems"]))
        with open(os.path.join(self.a, "report.json"), "w", encoding="utf-8") as fh:
            fh.write("not json")
        with open(os.path.join(self.b, "report.json"), "w", encoding="utf-8") as fh:
            json.dump({"recipes": []}, fh)
        result = compare_shots.compare_runs(self.a, self.b, proof=["01-recipe"])
        self.assertEqual(len(result["proof_problems"]), 1)
        self.assertIn("before run", result["proof_problems"][0])
        self.assertIn("missing or unreadable", result["proof_problems"][0])
        self.assertEqual(compare_shots.main([self.a, self.b, "--proof", "01-recipe"]), 1)

    def test_parent_report_fallback_is_allowlist_only_and_target_locked(self):
        repo = os.path.join(self.tmp, "repo")
        before = os.path.join(repo, "docs", "proof", "451", "windows")
        after = os.path.join(self.tmp, "after-451-windows")
        for run in (before, after):
            os.makedirs(os.path.join(run, "01-recipe"))
        make_image(os.path.join(before, "01-recipe", "001-s1.png"))
        make_image(os.path.join(after, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        with open(os.path.join(after, "report.json"), "w", encoding="utf-8") as fh:
            json.dump({"recipes": []}, fh)
        parent_report = os.path.join(repo, "docs", "proof", "451", "report.json")
        report = {"target": "windows", "recipes": [
            {"name": "recipe", "evidence_folder": "01-recipe", "capture_warnings": [
                {"step": "s2", "capture": None, "warning": "capture is missing"}]}]}
        with open(parent_report, "w", encoding="utf-8") as fh:
            json.dump(report, fh)
        entry = {"path": "docs/proof/451/windows/00-legacy", "kind": "folder",
                 "reason": "recipe drift", "steps": ["legacy-step"]}
        with mock.patch.object(compare_shots, "REPO_ROOT", repo):
            strict = compare_shots.compare_runs(before, after, proof=["01-recipe"], grandfathered=[])
            self.assertTrue(any("report.json is missing or unreadable" in p
                                for p in strict["proof_problems"]))
            self.assertFalse(any("capture warning" in p for p in strict["proof_problems"]))
            fallback = compare_shots.compare_runs(before, after, proof=["01-recipe"], grandfathered=[entry])
            self.assertTrue(any("capture warning in the before run at s2" in p
                                for p in fallback["proof_problems"]))
            report["target"] = "linux"
            with open(parent_report, "w", encoding="utf-8") as fh:
                json.dump(report, fh)
            mismatch = compare_shots.compare_runs(before, after, proof=["01-recipe"], grandfathered=[entry])
        self.assertTrue(any("target linux does not match proof target windows" in p
                            for p in mismatch["proof_problems"]))
        self.assertFalse(any("capture warning" in p for p in mismatch["proof_problems"]))

    def test_proof_mode_rejects_a_non_object_report_cleanly(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        for root in (self.a, self.b):
            with open(os.path.join(root, "report.json"), "w", encoding="utf-8") as fh:
                json.dump([], fh)
        result = compare_shots.compare_runs(self.a, self.b, proof=["01-recipe"])
        self.assertEqual(len(result["proof_problems"]), 2)
        self.assertTrue(all("not a JSON object" in p for p in result["proof_problems"]))

    def test_pathless_warning_in_an_undeclared_folder_stays_green(self):
        for run in (self.a, self.b):
            os.makedirs(os.path.join(run, "02-other"))
        make_image(os.path.join(self.a, "02-other", "001-s1.png"))
        make_image(os.path.join(self.b, "02-other", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        for run in (self.a, self.b):
            report = {"recipes": [{"name": "recipe", "capture_warnings": [
                {"step": "s2", "capture": None, "warning": "capture is missing"}]}]}
            with open(os.path.join(run, "report.json"), "w", encoding="utf-8") as fh:
                json.dump(report, fh)
        result = compare_shots.compare_runs(self.a, self.b, proof=["02-other"])
        self.assertEqual(result["proof_problems"], [])
        self.assertEqual(compare_shots.main([self.a, self.b, "--proof", "02-other"]), 0)

    def test_an_empty_warning_still_fails_with_its_step_id(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        report = {"recipes": [{"name": "recipe", "capture_warnings": [
            {"step": "s2", "capture": None, "warning": ""}]}]}
        for root in (self.a, self.b):
            with open(os.path.join(root, "report.json"), "w", encoding="utf-8") as fh:
                json.dump(report, fh)
        result = compare_shots.compare_runs(self.a, self.b, proof=["01-recipe"])
        self.assertEqual(len(result["proof_problems"]), 2)
        self.assertTrue(all("at s2" in p and "without details" in p for p in result["proof_problems"]))

    def test_an_ambiguous_legacy_folder_still_escalates_a_pathless_warning(self):
        for run in (self.a, self.b):
            os.makedirs(os.path.join(run, "02-recipe"))
        make_image(os.path.join(self.a, "02-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "02-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        for run in (self.a, self.b):
            report = {"recipes": [{"name": "recipe", "capture_warnings": [
                {"step": "s2", "capture": None, "warning": "capture is missing"}]}]}
            with open(os.path.join(run, "report.json"), "w", encoding="utf-8") as fh:
                json.dump(report, fh)
        result = compare_shots.compare_runs(self.a, self.b, proof=["02-recipe"])
        self.assertEqual(len(result["proof_problems"]), 2)
        self.assertTrue(all(p.startswith("02-recipe:") for p in result["proof_problems"]))

    def test_proof_mode_fails_a_one_sided_capture_under_a_declared_folder(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        make_image(os.path.join(self.a, "01-recipe", "002-s2.png"))
        result = compare_shots.compare_runs(self.a, self.b, proof=["01-recipe"])
        self.assertEqual(len(result["proof_problems"]), 1)
        self.assertIn("01-recipe/002-s2.png", result["proof_problems"][0])
        self.assertIn("missing from the after run", result["proof_problems"][0])
        self.assertEqual(compare_shots.main([self.a, self.b, "--proof", "01-recipe"]), 1)

    def test_proof_mode_fails_a_declared_pair_whose_pixel_sizes_differ(self):
        pair = "01-recipe/001-s1.png"
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"), size=(8, 6))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), size=(9, 6))
        result = compare_shots.compare_runs(self.a, self.b, proof=[pair])
        self.assertEqual(len(result["proof_problems"]), 1)
        self.assertIn("differ in pixel size", result["proof_problems"][0])
        self.assertEqual(compare_shots.main([self.a, self.b, "--proof", pair]), 1)

    def test_a_syntax_error_comparing_a_declared_pair_is_a_proof_failure(self):
        pair = "01-recipe/001-s1.png"
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"))
        with mock.patch.object(compare_shots, "compare_pair", side_effect=SyntaxError("bad PNG")):
            result = compare_shots.compare_runs(self.a, self.b, proof=[pair])
        self.assertEqual(len(result["proof_problems"]), 1)
        self.assertIn("missing or unreadable", result["proof_problems"][0])

    def test_main_refuses_missing_or_empty_inputs_even_allowing_diffs(self):
        missing = os.path.join(self.tmp, "missing")
        with self.assertRaises(SystemExit):
            compare_shots.main([missing, self.b, "--allow-diff"])
        with self.assertRaises(SystemExit):
            compare_shots.main([self.a, self.b, "--allow-diff"])
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        with self.assertRaises(SystemExit):
            compare_shots.main([self.a, self.b, "--allow-diff"])

    def test_out_equal_to_an_input_is_refused(self):
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"))
        for root in (self.a, self.b):
            with self.assertRaises(SystemExit):
                compare_shots.main([self.a, self.b, "--out", root])

    def test_rerun_removes_only_its_own_stale_side_by_side(self):
        out = os.path.join(self.tmp, "out")
        make_image(os.path.join(self.a, "01-recipe", "001-s1.png"))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"), changed=((1, 1), (99, 0, 0)))
        compare_shots.compare_runs(self.a, self.b, out)
        written = os.path.join(out, "01-recipe_001-s1.png")
        unrelated = os.path.join(out, "unrelated.png")
        make_image(unrelated)
        self.assertTrue(os.path.isfile(written))
        make_image(os.path.join(self.b, "01-recipe", "001-s1.png"))
        compare_shots.compare_runs(self.a, self.b, out)
        self.assertFalse(os.path.exists(written))
        self.assertTrue(os.path.isfile(unrelated))


if __name__ == "__main__":
    unittest.main()
