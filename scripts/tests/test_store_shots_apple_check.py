"""The Apple Store screenshot validator refuses captures outside the Mac App Store sizes."""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))

from store_shots_apple_check import StoreShotsAppleCheckTests  # noqa: F401,E402
