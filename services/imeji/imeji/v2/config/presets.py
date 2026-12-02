"""Style preset loader for IMEJI v2 image & audio presets."""

from __future__ import annotations

from pathlib import Path
from typing import Any

import yaml


class PresetStore:
    """Loads and queries YAML presets from config/presets/."""

    def __init__(self, presets_dir: Path) -> None:
        self._dir = presets_dir
        self._image_presets: dict[str, dict[str, Any]] = {}
        self._audio_presets: dict[str, dict[str, Any]] = {}
        self.reload()

    def reload(self) -> None:
        self._image_presets = self._load_yaml(self._dir / "image_presets.yaml")
        self._audio_presets = self._load_yaml(self._dir / "audio_presets.yaml")

    @staticmethod
    def _load_yaml(path: Path) -> dict[str, dict[str, Any]]:
        if not path.is_file():
            return {}
        data = yaml.safe_load(path.read_text(encoding="utf-8"))
        if not isinstance(data, dict):
            return {}
        return {str(k): dict(v) for k, v in data.items() if isinstance(v, dict)}

    def get_image_preset(self, name: str | None) -> dict[str, Any]:
        if not name:
            return {}
        if name not in self._image_presets:
            raise ValueError(f"Unknown image style_preset: '{name}'")
        return dict(self._image_presets[name])

    def get_audio_preset(self, name: str | None) -> dict[str, Any]:
        if not name:
            return {}
        if name not in self._audio_presets:
            raise ValueError(f"Unknown audio style_preset: '{name}'")
        return dict(self._audio_presets[name])

    def list_image_presets(self) -> list[str]:
        return sorted(self._image_presets.keys())

    def list_audio_presets(self) -> list[str]:
        return sorted(self._audio_presets.keys())
