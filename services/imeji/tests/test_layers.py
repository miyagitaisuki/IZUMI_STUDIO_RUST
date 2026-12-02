"""Tests for Izumi layered rig, validator, and 0-VND lip-sync composer."""

from __future__ import annotations

import io
from pathlib import Path

from fastapi.testclient import TestClient
from PIL import Image

from imeji.config import BASE_DIR
from imeji.layers import compose_izumi_frame, ensure_starter_layers, extract_slot_crop, get_layers_dir, validate_layers
from imeji.server import create_app


def test_real_izumi_layers_valid_and_compose(izumi_base_dir: Path) -> None:
    layers_dir = get_layers_dir(izumi_base_dir)
    res = validate_layers(layers_dir)
    assert res["valid"] is True
    assert res["valid_count"] >= 29
    assert res["missing"] == []
    assert res["size_mismatches"] == []

    frame = compose_izumi_frame(layers_dir, body="school", eyes="smile", eyebrows="happy", mouth="a")
    assert frame.size == (1432, 2000)
    assert frame.mode == "RGBA"

    # Extract mouth crop back and verify exact slot dimensions
    mouth_crop = extract_slot_crop(frame, "mouth", layers_dir)
    assert mouth_crop.size == (190, 115)

    # Ensure no empty expression layers (e.g. eyebrows/thinking.png)
    with Image.open(layers_dir / "eyebrows" / "thinking.png") as think_img:
        assert think_img.getbbox() is not None


def test_izumi_compose_and_validate_endpoints(izumi_base_dir: Path) -> None:
    app = create_app(db_path=":memory:", base_dir=izumi_base_dir)
    with TestClient(app) as client:
        v = client.get("/v1/characters/izumi/layers/validate")
        assert v.status_code == 200
        assert v.json()["valid"] is True

        comp = client.get("/v1/characters/izumi/compose?body=default&eyes=closed&eyebrows=thinking&mouth=o&format=png")
        assert comp.status_code == 200
        assert comp.headers["content-type"] == "image/png"
        with Image.open(io.BytesIO(comp.content)) as img:
            assert img.size == (1432, 2000)

        bad = client.get("/v1/characters/izumi/compose?mouth=invalid_viseme")
        assert bad.status_code == 400


def test_ensure_starter_layers_in_tmp(tmp_path: Path) -> None:
    tmp_layers = tmp_path / "layers"
    tmp_layers.mkdir(parents=True, exist_ok=True)
    (tmp_layers / "slots.json").write_text(
        (get_layers_dir(BASE_DIR) / "slots.json").read_text(encoding="utf-8"),
        encoding="utf-8",
    )
    out = ensure_starter_layers(tmp_layers)
    assert len(out["created"]) >= 29
    assert out["validation"]["valid"] is True
