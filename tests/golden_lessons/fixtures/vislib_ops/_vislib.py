"""Compatibility shim for legacy lessons/<name>/make_visuals.py imports.

All shared visual components now live in `scripts/vislib/`.
New scripts should import directly from `scripts.vislib`.
"""
import os
import sys

_REPO_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
if _REPO_ROOT not in sys.path:
    sys.path.insert(0, _REPO_ROOT)

from scripts.vislib import *  # noqa: E402, F401, F403
