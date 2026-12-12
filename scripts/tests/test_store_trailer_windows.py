"""Tests for the Windows Store trailer recorder/finisher."""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))

from store_trailer_windows import StoreTrailerWindowsTests  # noqa: F401,E402
