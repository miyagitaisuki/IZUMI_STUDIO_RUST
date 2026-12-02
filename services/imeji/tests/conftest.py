"""Shared fixtures.

Izumi's art (layer PNGs under `assets/characters/izumi/layers/<slot>/`, outfit folders under
`assets/characters/izumi/outfits/`) lives outside git: only `layers/slots.json` is tracked. On a working machine the
tests check the real art. On a checkout without any of it (CI), they run against stand-ins built in a temp folder:
starter layers from `ensure_starter_layers` (sized from the tracked `slots.json`) and small outfit folders.
If only part of the art is there, the real folder is used, so missing art stays a real failure.
"""

from __future__ import annotations

import shutil
from pathlib import Path

import pytest
from PIL import Image

from imeji.config import BASE_DIR
from imeji.layers import ensure_starter_layers, get_layers_dir

# Outfit folders the tests look for, and how many PNG frames each stand-in gets.
_STAND_IN_OUTFITS = {"izumi_winter": 8, "izumi_teacher": 1, "izumi_beach": 1}


def _has_real_art(base: Path) -> bool:
    izumi = base / "assets" / "characters" / "izumi"
    return (izumi / "outfits").is_dir() or any(p.is_dir() for p in get_layers_dir(base).iterdir())


@pytest.fixture(scope="session")
def izumi_base_dir(tmp_path_factory: pytest.TempPathFactory) -> Path:
    if _has_real_art(BASE_DIR):
        return BASE_DIR

    base = tmp_path_factory.mktemp("imeji_base")
    layers = get_layers_dir(base)
    layers.mkdir(parents=True)
    shutil.copy2(get_layers_dir(BASE_DIR) / "slots.json", layers / "slots.json")
    ensure_starter_layers(layers)

    outfits = base / "assets" / "characters" / "izumi" / "outfits"
    for name, frames in _STAND_IN_OUTFITS.items():
        folder = outfits / name
        folder.mkdir(parents=True)
        for i in range(frames):
            Image.new("RGBA", (4, 4), (255, 255, 255, 255)).save(folder / f"{name}_{i:02d}.png")
        Image.new("RGB", (4, 4), (255, 255, 255)).save(folder / f"{name}_preview.webp")
    return base
