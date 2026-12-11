"""The Apple Store screenshot collector writes opaque 8-bit RGB PNGs."""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))

from store_shots_apple_collect import StoreShotsAppleCollectTests  # noqa: F401,E402
