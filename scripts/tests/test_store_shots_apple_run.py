"""The Apple Store screenshot runner collects and validates after a green suite."""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))

from store_shots_apple_run import StoreShotsAppleRunTests  # noqa: F401,E402
