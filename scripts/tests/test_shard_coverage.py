"""The Windows script-test shards cover every test file exactly once.

A new scripts/tests/test_*.py file must run in exactly one shard of the sharded CI job —
a file in no shard never runs on Windows at all, and a file in two runs twice. The
assignment is by sorted position modulo the shard count, so coverage is by construction;
this test pins it so a broken sharder fails loudly instead of silently dropping tests.
"""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

import sharded_unittest


class ShardCoverageTests(unittest.TestCase):
    def test_the_two_shards_cover_every_test_file_exactly_once(self):
        everything = sharded_unittest.test_files()
        self.assertGreater(len(everything), 0)
        shard_zero = sharded_unittest.shard_modules(0, 2)
        shard_one = sharded_unittest.shard_modules(1, 2)
        both = set(shard_zero) & set(shard_one)
        self.assertEqual(both, set(), f"files in both shards: {sorted(both)}")
        covered = sorted(shard_zero + shard_one)
        missing = sorted(set(everything) - set(covered))
        self.assertEqual(missing, [], f"files in NO shard — they never run on Windows: {missing}")
        self.assertEqual(covered, sorted(everything))

    def test_the_shards_are_balanced_within_one_file(self):
        shard_zero = len(sharded_unittest.shard_modules(0, 2))
        shard_one = len(sharded_unittest.shard_modules(1, 2))
        self.assertLessEqual(abs(shard_zero - shard_one), 1)

    def test_this_file_itself_is_covered(self):
        everything = sharded_unittest.test_files()
        self.assertIn("test_shard_coverage", everything)


if __name__ == "__main__":
    unittest.main()
