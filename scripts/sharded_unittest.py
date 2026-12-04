"""Run one shard of the scripts/tests unittest files.

Usage: python scripts/sharded_unittest.py <shard-index> <shard-count> [-v]

The Windows script-test job ran 29 of its 30-minute limit because the suite is ~57 files of
mostly fast tests: the wall time is the count, not one runaway. Sharding by sorted position
keeps the split deterministic and covering: a new test file lands in exactly one shard by
construction, which test_shard_coverage.py pins.
"""
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TESTS = ROOT / "scripts" / "tests"


def test_files():
    return sorted(path.name[:-3] for path in TESTS.glob("test_*.py"))


def shard_modules(index, count):
    return [name for position, name in enumerate(test_files()) if position % count == index]


def main():
    index, count = int(sys.argv[1]), int(sys.argv[2])
    verbosity = 2 if "-v" in sys.argv else 1
    modules = shard_modules(index, count)
    print(f"shard {index}/{count}: {len(modules)} files")
    suite = unittest.TestSuite()
    loader = unittest.TestLoader()
    for name in modules:
        suite.addTests(loader.loadTestsFromName(name))
    result = unittest.TextTestRunner(verbosity=verbosity).run(suite)
    return 0 if result.wasSuccessful() else 1


if __name__ == "__main__":
    sys.path.insert(0, str(ROOT))
    sys.path.insert(0, str(TESTS))
    sys.exit(main())
