"""The Microsoft Store screenshot collector copies only the receipts' unscaled 1920x1080 PNGs."""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))

from store_shots_collect import StoreShotsCollectTests  # noqa: F401,E402
