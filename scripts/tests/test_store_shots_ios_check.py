"""The iOS Store screenshot validator refuses captures outside the App Store sizes."""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))

from store_shots_ios_check import StoreShotsIosCheckTests  # noqa: F401,E402
