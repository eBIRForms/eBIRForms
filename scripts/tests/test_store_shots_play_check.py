"""The Play Store screenshot validator refuses captures outside the phone rule."""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))

from store_shots_play_check import StoreShotsPlayCheckTests  # noqa: F401,E402
