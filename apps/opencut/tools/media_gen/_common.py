"""Shared helpers for OpenCut media generation tools."""

from __future__ import annotations

import os
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ENV_CANDIDATES = (
    ROOT / ".env",
    ROOT.parent / "IMEJI" / ".env",
)


def load_env_if_needed() -> Path | None:
    """Load GEMINI_API_KEY from OpenCut .env or sibling IMEJI/.env if unset."""
    if os.environ.get("GEMINI_API_KEY"):
        return None
    for env_file in ENV_CANDIDATES:
        if not env_file.exists():
            continue
        for raw_line in env_file.read_text(encoding="utf-8").splitlines():
            line = raw_line.strip()
            if not line or line.startswith("#") or "=" not in line:
                continue
            key, value = line.split("=", 1)
            key = key.strip()
            value = value.strip().strip('"').strip("'")
            if key == "GEMINI_API_KEY" and value:
                os.environ["GEMINI_API_KEY"] = value
                return env_file
    return None
