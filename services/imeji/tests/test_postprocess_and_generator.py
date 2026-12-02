"""Unit tests for postprocess.py and generator.py."""

from __future__ import annotations

import io
import sqlite3
from pathlib import Path

import pytest
from PIL import Image, ImageDraw

from imeji.budget import get_budget_status, set_bucket_caps
from imeji.cache import register_asset
from imeji.db import init_db
from imeji.generator import (
    GeneratorError,
    collect_batch_jobs,
    enqueue_batch_items,
    estimate_generation_cost,
    generate_now,
    submit_batch_queue,
)
from imeji.postprocess import (
    auto_qc_image,
    export_png_webp,
    reject_to_raw,
    slice_sprite_sheet,
)


@pytest.fixture()
def conn(tmp_path: Path):
    c = init_db(tmp_path / "test_gen.db")
    set_bucket_caps(c, izumi_vnd=77_547, illustrations_vnd=155_095, experimental_vnd=25_849, billing_month="2026-11")
    yield c
    c.close()


def _make_chroma_sheet() -> Image.Image:
    """Create a 2x2 chroma-green sprite sheet: 3 valid sprites, 1 empty cell."""
    sheet = Image.new("RGBA", (800, 1200), (0, 255, 0, 255))
    draw = ImageDraw.Draw(sheet)
    # Cell (0,0), (0,1), (1,0) have character silhouettes; (1,1) is empty green
    for cx, cy in [(200, 300), (600, 300), (200, 900)]:
        draw.rectangle([cx - 80, cy - 200, cx + 80, cy + 220], fill=(240, 180, 190, 255))
        draw.ellipse([cx - 60, cy - 260, cx + 60, cy - 160], fill=(50, 70, 140, 255))
    return sheet


def test_slice_sheet_chroma_foot_anchor_and_auto_qc(tmp_path: Path) -> None:
    sheet = _make_chroma_sheet()
    frames = slice_sprite_sheet(sheet, rows=2, cols=2, bg_mode="chroma_green")
    assert len(frames) == 4

    passed_count = 0
    rejected_count = 0
    for idx, (frame, meta) in enumerate(frames):
        ok, report = auto_qc_image(frame, expected_size=(1432, 2000), check_foot_anchor=True)
        if ok:
            passed_count += 1
            assert len(report["phash"]) == 16
            assert meta["foot_y"] == 1980
            exported = export_png_webp(frame, tmp_path / "out", f"frame_{idx}")
            assert exported["png_path"].exists()
            assert exported["webp_path"].exists()
        else:
            rejected_count += 1
            rej_path = reject_to_raw(frame, f"frame_{idx}.png", report, raw_dir=tmp_path / "raw")
            assert rej_path.exists()
            assert (tmp_path / "raw" / "rejected" / f"frame_{idx}_qc.json").exists()

    assert passed_count == 3
    assert rejected_count == 1


def test_estimate_enqueue_and_batch_auto_release_on_failure(conn: sqlite3.Connection, tmp_path: Path) -> None:
    # Seed 1 approved 16:9 asset so 1:1 smart-crop and 16:9 exact hit cost 0 VND
    img_dir = tmp_path / "assets" / "illustrations"
    img_dir.mkdir(parents=True, exist_ok=True)
    Image.new("RGBA", (1600, 900), (100, 150, 200, 255)).save(img_dir / "vocab_nomu_16x9.png")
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
    )

    items = [
        {"concept_id": "vocab:nomu", "style_preset": "minna_flat_v1", "aspect_ratio": "16:9"},
        {"concept_id": "vocab:nomu", "style_preset": "minna_flat_v1", "aspect_ratio": "1:1"},
        {"concept_id": "vocab:taberu", "style_preset": "minna_flat_v1", "aspect_ratio": "16:9"},
    ]

    est = estimate_generation_cost(conn, items, tier="batch_flash", bucket="illustrations", base_dir=tmp_path)
    assert est["cache_hits_0vnd"] == 1
    assert est["smart_crop_0vnd"] == 1
    assert est["need_generation"] == 1
    assert est["selected_tier_cost_vnd"] == 450

    # Default dry_run=True does not mutate DB
    dry = enqueue_batch_items(
        conn, items, estimate_token=est["estimate_token"], dry_run=True, base_dir=tmp_path
    )
    assert dry["dry_run"] is True
    assert dry["would_queue"] == 1

    # Real enqueue
    enq = enqueue_batch_items(
        conn, items, estimate_token=est["estimate_token"], dry_run=False, base_dir=tmp_path
    )
    assert len(enq["queued_ids"]) == 1

    # Simulated provider failure must auto-release reserved budget back to 0
    def failing_submit(_payloads):
        raise RuntimeError("Gemini network timeout")

    with pytest.raises(RuntimeError, match="Gemini network timeout"):
        submit_batch_queue(
            conn,
            dry_run=False,
            billing_month="2026-11",
            provider_submit_fn=failing_submit,
        )

    assert get_budget_status(conn, "2026-11")["used_vnd"] == 0

    # Successful submit reserves 450 VND
    res = submit_batch_queue(
        conn,
        dry_run=False,
        billing_month="2026-11",
        provider_submit_fn=lambda _payloads: "batch_job_001",
    )
    assert res["submitted_count"] == 1
    assert res["provider_batch_job_id"] == "batch_job_001"
    assert get_budget_status(conn, "2026-11")["used_vnd"] == 450


def test_generate_now_confirm_and_auto_release(conn: sqlite3.Connection) -> None:
    item = {"concept_id": "vocab:hashiru", "style_preset": "minna_flat_v1", "aspect_ratio": "16:9"}
    est = estimate_generation_cost(conn, [item], tier="realtime_flash", bucket="illustrations")

    with pytest.raises(GeneratorError) as exc_conf:
        generate_now(
            conn, item, estimate_token=est["estimate_token"], confirm_spend=False, dry_run=False
        )
    assert exc_conf.value.error_code == "CONFIRM_SPEND_REQUIRED"

    # Mock successful generation
    buf = io.BytesIO()
    Image.new("RGBA", (64, 64), (255, 0, 0, 255)).save(buf, format="PNG")
    out = generate_now(
        conn,
        item,
        estimate_token=est["estimate_token"],
        confirm_spend=True,
        tier="realtime_flash",
        dry_run=False,
        billing_month="2026-11",
        provider_generate_fn=lambda _p, _m, _r, _refs: buf.getvalue(),
    )
    assert out["cost_vnd"] == 900
    assert len(out["image_bytes"]) > 0
    assert get_budget_status(conn, "2026-11")["used_vnd"] == 900


def test_collect_batch_jobs_and_auto_postprocess(conn: sqlite3.Connection, tmp_path: Path) -> None:
    items = [
        {"concept_id": "vocab:mizu", "style_preset": "minna_flat_v1", "aspect_ratio": "16:9", "tags": ["N5"]},
        {"concept_id": "vocab:pan", "style_preset": "minna_flat_v1", "aspect_ratio": "16:9", "tags": ["N5"]},
    ]
    est = estimate_generation_cost(conn, items, tier="batch_flash", bucket="illustrations", base_dir=tmp_path)
    enqueue_batch_items(conn, items, estimate_token=est["estimate_token"], dry_run=False, base_dir=tmp_path)
    submit_batch_queue(
        conn,
        dry_run=False,
        billing_month="2026-11",
        provider_submit_fn=lambda _p: "batches/job_ok_1",
    )
    assert get_budget_status(conn, "2026-11")["used_vnd"] == 900

    # First poll: running
    running = collect_batch_jobs(
        conn,
        base_dir=tmp_path,
        provider_poll_fn=lambda _jid: {"state": "running"},
    )
    assert running["in_progress"] == 2

    # Second poll: succeeded with 2 valid images
    buf1 = io.BytesIO()
    Image.new("RGBA", (320, 180), (40, 140, 220, 255)).save(buf1, format="PNG")
    buf2 = io.BytesIO()
    Image.new("RGBA", (320, 180), (220, 140, 40, 255)).save(buf2, format="PNG")

    done = collect_batch_jobs(
        conn,
        base_dir=tmp_path,
        provider_poll_fn=lambda _jid: {"state": "succeeded", "results": [buf1.getvalue(), buf2.getvalue()]},
    )
    assert done["completed"] == 2
    assert done["failed"] == 0
    rows = conn.execute("SELECT status, resulting_asset_id FROM batch_queue").fetchall()
    assert all(r["status"] == "completed" and r["resulting_asset_id"] for r in rows)
    assert (tmp_path / "assets" / "illustrations" / "minna_flat_v1" / "vocab_mizu__default__16_9.webp").exists()

    # Test failed batch job auto-releases budget
    item_fail = [{"concept_id": "vocab:sora", "style_preset": "minna_flat_v1", "aspect_ratio": "16:9"}]
    est2 = estimate_generation_cost(conn, item_fail, tier="batch_flash", bucket="illustrations", base_dir=tmp_path)
    enqueue_batch_items(conn, item_fail, estimate_token=est2["estimate_token"], dry_run=False, base_dir=tmp_path)
    submit_batch_queue(
        conn,
        dry_run=False,
        billing_month="2026-11",
        provider_submit_fn=lambda _p: "batches/job_fail_1",
    )
    assert get_budget_status(conn, "2026-11")["used_vnd"] == 1350

    failed = collect_batch_jobs(
        conn,
        job_id="batches/job_fail_1",
        billing_month="2026-11",
        base_dir=tmp_path,
        provider_poll_fn=lambda _jid: {"state": "failed", "error": "JOB_STATE_FAILED"},
    )
    assert failed["failed"] == 1
    assert get_budget_status(conn, "2026-11")["used_vnd"] == 900

    # Test generate_now with auto_postprocess=True
    item_rt = {"concept_id": "vocab:yama", "style_preset": "minna_flat_v1", "aspect_ratio": "16:9", "tags": ["N5"]}
    est3 = estimate_generation_cost(conn, [item_rt], tier="realtime_flash", bucket="illustrations", base_dir=tmp_path)
    rt = generate_now(
        conn,
        item_rt,
        estimate_token=est3["estimate_token"],
        confirm_spend=True,
        tier="realtime_flash",
        dry_run=False,
        billing_month="2026-11",
        auto_postprocess=True,
        base_dir=tmp_path,
        provider_generate_fn=lambda _p, _m, _r, _refs: buf1.getvalue(),
    )
    assert rt["qc_passed"] is True
    assert rt["qc_status"] == "pending"
    assert (tmp_path / rt["webp_relpath"]).exists()
