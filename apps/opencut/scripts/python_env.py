#!/usr/bin/env python3
"""Standard-library helper to resolve the unified `uv` `.venv` Python interpreter.

Keeps core `scripts/` stdlib-only while automatically locating optional heavy packages
(`faster-whisper`, `fugashi`, `sudachipy`, `pydantic`, `PIL`) installed via:

    uv sync --python 3.12 --extra nlp
    uv sync --python 3.12 --extra all

Resolution order:
  1. `OPENCUT_NLP_PYTHON` (explicit override)
  2. `OPENCUT_TAGGER_PYTHON` (backward-compatible override)
  3. `<repo>/.venv/Scripts/python.exe` (Windows) or `<repo>/.venv/bin/python` (POSIX)
  4. `sys.executable` (current interpreter)
"""
from __future__ import annotations

import os
from pathlib import Path
import sys

REPO = Path(__file__).resolve().parent.parent


def repo_venv_python(repo: Path = REPO) -> Path | None:
    """Return `<repo>/.venv` Python executable if present."""
    candidates = [
        repo / ".venv" / "Scripts" / "python.exe",
        repo / ".venv" / "bin" / "python",
        repo / ".venv" / "bin" / "python3",
    ]
    for path in candidates:
        if path.is_file():
            return path
    return None


def resolve_nlp_python(repo: Path = REPO) -> Path:
    """Resolve the Python interpreter for NLP/QC workloads (faster-whisper, fugashi, sudachipy)."""
    for env_name in ("OPENCUT_NLP_PYTHON", "OPENCUT_TAGGER_PYTHON"):
        raw = os.environ.get(env_name, "").strip()
        if raw:
            p = Path(raw)
            if p.is_file():
                return p
    venv_py = repo_venv_python(repo)
    if venv_py is not None:
        return venv_py
    return Path(sys.executable)


def is_same_python(path: Path) -> bool:
    """Check whether `path` points to the currently running Python interpreter."""
    try:
        return path.resolve() == Path(sys.executable).resolve()
    except OSError:
        return str(path) == str(sys.executable)
