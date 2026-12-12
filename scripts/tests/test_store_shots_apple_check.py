"""The Apple Store screenshot validator refuses wrong sizes, alpha and 16-bit PNGs."""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))

from store_shots_apple_check import StoreShotsAppleCheckTests  # noqa: F401,E402
