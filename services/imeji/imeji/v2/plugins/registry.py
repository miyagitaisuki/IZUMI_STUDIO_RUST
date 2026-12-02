"""Hot-swappable PluginRegistry supporting built-ins, entry points, and drop-in files."""

from __future__ import annotations

import importlib.metadata
import importlib.util
from pathlib import Path
from typing import Callable

from .base import AudioProvider, BaseProvider, ImageProvider


class PluginRegistry:
    """Manages ImageProvider and AudioProvider plugins without core engine changes."""

    def __init__(self) -> None:
        self._image: dict[str, ImageProvider] = {}
        self._audio: dict[str, AudioProvider] = {}

    def register(self, provider: BaseProvider) -> None:
        cap = provider.capabilities
        if cap.media_kind == "image" and isinstance(provider, ImageProvider):
            old = self._image.get(cap.name)
            if old is not None and old is not provider and old.is_loaded:
                old.unload()
            self._image[cap.name] = provider
        elif cap.media_kind == "audio" and isinstance(provider, AudioProvider):
            old = self._audio.get(cap.name)
            if old is not None and old is not provider and old.is_loaded:
                old.unload()
            self._audio[cap.name] = provider
        else:
            raise TypeError(f"Provider '{cap.name}' does not match media_kind='{cap.media_kind}'")

    def unregister(self, name: str) -> bool:
        prov = self._image.pop(name, None) or self._audio.pop(name, None)
        if prov is None:
            return False
        if prov.is_loaded:
            prov.unload()
        return True

    def discover_entry_points(self, group: str = "imeji.v2.providers") -> int:
        loaded = 0
        for ep in importlib.metadata.entry_points(group=group):
            factory: Callable[[], BaseProvider] = ep.load()
            self.register(factory())
            loaded += 1
        return loaded

    def discover_directory(self, plugins_dir: Path) -> int:
        if not plugins_dir.is_dir():
            return 0
        loaded = 0
        for py_file in sorted(plugins_dir.glob("*.py")):
            if py_file.name.startswith("_"):
                continue
            spec = importlib.util.spec_from_file_location(f"imeji_v2_ext_{py_file.stem}", py_file)
            if spec and spec.loader:
                mod = importlib.util.module_from_spec(spec)
                spec.loader.exec_module(mod)
                if hasattr(mod, "register_plugins"):
                    mod.register_plugins(self)
                    loaded += 1
        return loaded

    def get_image(self, name: str) -> ImageProvider:
        if name not in self._image:
            raise KeyError(f"Unknown ImageProvider: '{name}'")
        return self._image[name]

    def get_audio(self, name: str) -> AudioProvider:
        if name not in self._audio:
            raise KeyError(f"Unknown AudioProvider: '{name}'")
        return self._audio[name]

    def get_any(self, name: str) -> BaseProvider:
        if name in self._image:
            return self._image[name]
        if name in self._audio:
            return self._audio[name]
        raise KeyError(f"Unknown provider: '{name}'")

    def list_all(self) -> list[dict[str, object]]:
        items: list[BaseProvider] = list(self._image.values()) + list(self._audio.values())
        return [
            {
                "name": p.capabilities.name,
                "media_kind": p.capabilities.media_kind,
                "runtime": p.capabilities.runtime,
                "uses_gpu": p.capabilities.uses_gpu,
                "loaded": p.is_loaded,
                "vram_estimate_mb": p.capabilities.vram_estimate_mb,
                "ram_estimate_mb": p.capabilities.ram_estimate_mb,
                "supported_tasks": list(p.capabilities.supported_tasks),
            }
            for p in items
        ]
