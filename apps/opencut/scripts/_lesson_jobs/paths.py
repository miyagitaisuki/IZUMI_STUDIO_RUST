"""Where lesson_jobs keeps its files: the one place these paths are defined.

Modules read them as `paths.REPO`, `paths.LESSONS`, ... at call time, so a test (or a caller) points the whole
job server at another folder by setting the attribute here, e.g. `mock.patch.object(paths, "LESSONS", tmp)`.
`SCRIPTS` and `JOBS_DIR` are worked out from `REPO` once, at import.
"""
from __future__ import annotations

import os
import sys
from pathlib import Path

FROZEN = bool(getattr(sys, "frozen", False))
REPO = Path(os.environ["OPENCUT_REPO"]).resolve() if os.environ.get("OPENCUT_REPO") else (
    Path(sys.executable).resolve().parent if FROZEN else Path(__file__).resolve().parent.parent.parent
)
SCRIPTS = REPO / "scripts"
LESSONS = REPO / "lessons"
JOBS_DIR = LESSONS / "_jobs"
DEFAULT_MASCOT = "apps/intro/public/avatars/izumi"
CONFIG_PATH = Path.home() / ".opencut" / "dashboard_config.json"
