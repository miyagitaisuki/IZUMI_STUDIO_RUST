"""Core configuration and style preset loader for imeji."""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path
from typing import Any


def _resolve_base_dir() -> Path:
    env_dir = os.environ.get("IMEJI_BASE_DIR")
    if env_dir:
        return Path(env_dir)
    if getattr(sys, "frozen", False):
        exe_dir = Path(sys.executable).resolve().parent
        for candidate in (exe_dir, exe_dir.parent, Path.cwd()):
            if (candidate / "assets").exists() or (candidate / "styles").exists():
                return candidate
        return exe_dir
    return Path(__file__).resolve().parent.parent


BASE_DIR = _resolve_base_dir()


def _load_dotenv(env_path: Path) -> None:
    """Load KEY=VALUE pairs from .env without overriding existing environment variables."""
    if not env_path.is_file():
        return
    for raw_line in env_path.read_text(encoding="utf-8").splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        key, val = line.split("=", 1)
        key = key.strip()
        val = val.strip().strip('"').strip("'")
        if key and val:
            os.environ.setdefault(key, val)


_load_dotenv(BASE_DIR / ".env")

ASSETS_DIR = BASE_DIR / "assets"
STYLES_DIR = BASE_DIR / "styles"
RAW_DIR = BASE_DIR / "raw"
DB_PATH = Path(os.environ.get("IMEJI_DB_PATH", BASE_DIR / "imeji.db"))

# Monthly budget defaults (VND)
HARD_CAP_VND = 258_491
WARN_THRESHOLD_PCT = 80
FX_RATE_VND_PER_USD = 25_849

DEFAULT_BUCKET_CAPS_VND: dict[str, int] = {
    "izumi": 258_491,          # 100% dedicated to Izumi assets
    "illustrations": 0,        # Disabled (QBank/illustrations off)
    "experimental": 0,
}

PER_CALL_LIMIT_VND = 15_000
ESTIMATE_TOKEN_TTL_SECONDS = 600
SEMANTIC_THRESHOLD_DEFAULT = 0.85


def load_styles(styles_dir: Path | None = None) -> dict[str, dict[str, Any]]:
    """Load versioned style presets (.json, and .yaml/.yml if PyYAML is installed)."""
    target_dir = styles_dir or STYLES_DIR
    presets: dict[str, dict[str, Any]] = {}
    if not target_dir.exists():
        return presets

    try:
        import yaml  # type: ignore
    except ImportError:
        yaml = None

    for path in sorted(target_dir.iterdir()):
        if not path.is_file():
            continue
        suffix = path.suffix.lower()
        if suffix == ".json":
            data = json.loads(path.read_text(encoding="utf-8"))
        elif suffix in {".yaml", ".yml"} and yaml is not None:
            data = yaml.safe_load(path.read_text(encoding="utf-8")) or {}
        else:
            continue

        preset_id = data.get("id") or path.stem
        presets[preset_id] = data

    return presets
