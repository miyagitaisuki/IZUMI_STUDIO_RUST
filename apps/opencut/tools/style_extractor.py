#!/usr/bin/env python3
"""Compatibility CLI entry point (`tools/style_extractor.py`) forwarding to `scripts/style_miner.py`."""
from __future__ import annotations

from pathlib import Path
import sys

REPO = Path(__file__).resolve().parent.parent
if str(REPO / "scripts") not in sys.path:
    sys.path.insert(0, str(REPO / "scripts"))

from style_miner import main, mine_style  # noqa: E402, F401

if __name__ == "__main__":
    raise SystemExit(main())
