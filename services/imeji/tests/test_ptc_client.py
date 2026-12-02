"""Unit tests for imeji.ptc_client (local fallback + dry_run=True defaults)."""

from __future__ import annotations

from pathlib import Path

from PIL import Image

from imeji.cache import register_asset
from imeji.db import init_db
from imeji.ptc_client import ImejiClient


def test_ptc_client_local_fallback_and_dry_run(tmp_path: Path, izumi_base_dir: Path) -> None:
    db_file = tmp_path / "ptc_test.db"
    img_dir = tmp_path / "assets" / "illustrations"
    img_dir.mkdir(parents=True, exist_ok=True)
    Image.new("RGBA", (1600, 900), (80, 140, 200, 255)).save(img_dir / "vocab_nomu_16x9.png")

    conn = init_db(db_file)
    register_asset(
        conn,
        concept_id="vocab:nomu",
        asset_type="illustration",
        style_preset="minna_flat_v1",
        aspect_ratio="16:9",
        derivation_method="generated_batch_flash",
        png_relpath="assets/illustrations/vocab_nomu_16x9.png",
        width=1600,
        height=900,
        qc_status="approved",
        tags=["N5", "minna-06"],
    )
    conn.close()

    # Point to an unused port so fallback_local exercises imeji.db directly
    client = ImejiClient(api_url="http://127.0.0.1:18999", fallback_local=True, db_path=db_file, base_dir=tmp_path)

    b = client.budget_status()
    assert b["hard_cap_vnd"] == 258491

    scenes = [
        {"concept_id": "vocab:nomu", "style_preset": "minna_flat_v1", "aspect_ratio": "1:1"},
        {"concept_id": "vocab:taberu", "style_preset": "minna_flat_v1", "aspect_ratio": "16:9"},
    ]
    res = client.resolve_scenes(scenes, policy="cache_only")
    assert res["total"] == 2
    assert res["resolved_0vnd"] == 1
    assert res["missing"] == 1

    est = client.estimate(scenes, tier="batch_flash")
    assert est["need_generation"] == 1
    assert est["selected_tier_cost_vnd"] == 450

    dry_q = client.queue_batch(scenes, estimate_token=est["estimate_token"])
    assert dry_q["dry_run"] is True
    assert dry_q["would_queue"] == 1

    real_q = client.queue_batch(scenes, estimate_token=est["estimate_token"], dry_run=False)
    assert len(real_q["queued_ids"]) == 1

    # Catalog check against the outfits (real ones when present, see conftest.py)
    real_client = ImejiClient(api_url="http://127.0.0.1:18999", fallback_local=True, db_path=db_file, base_dir=izumi_base_dir)
    cat = real_client.izumi_catalog()
    assert "izumi_beach" in cat["outfits"]
    assert "izumi_winter" in cat["outfits"]
