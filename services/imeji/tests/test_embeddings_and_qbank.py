"""Tests for 0-VND local semantic embeddings and QBank N5-N4 batch planner."""

from __future__ import annotations

from pathlib import Path

from PIL import Image

from imeji.budget import set_bucket_caps
from imeji.cache import register_asset, resolve_asset_0vnd
from imeji.db import init_db
from imeji.embeddings import backfill_embeddings, compute_text_embedding
from imeji.qbank_bridge import build_qbank_illustration_items, plan_qbank_batch


def test_backfill_and_semantic_cache_hit(tmp_path: Path) -> None:
    conn = init_db(tmp_path / "emb.db")
    try:
        img_dir = tmp_path / "assets" / "illustrations" / "minna_flat_v1"
        img_dir.mkdir(parents=True, exist_ok=True)
        Image.new("RGBA", (320, 180), (50, 120, 200, 255)).save(img_dir / "vocab_taberu.png")

        register_asset(
            conn,
            concept_id="vocab:taberu",
            asset_type="illustration",
            style_preset="minna_flat_v1",
            aspect_ratio="16:9",
            derivation_method="generated_batch_flash",
            prompt_used="eating ramen noodles",
            png_relpath="assets/illustrations/minna_flat_v1/vocab_taberu.png",
            width=320,
            height=180,
            qc_status="approved",
        )

        bf = backfill_embeddings(conn, style_preset="minna_flat_v1")
        assert bf["indexed"] == 1

        q_vec, _ = compute_text_embedding("vocab:taberu eating ramen noodles")
        hit = resolve_asset_0vnd(
            conn,
            concept_id="vocab:eat_ramen",
            style_preset="minna_flat_v1",
            aspect_ratio="16:9",
            query_embedding=q_vec,
            semantic_threshold=0.70,
            base_dir=tmp_path,
        )
        assert hit is not None
        assert hit["resolution_source"] == "semantic_cache"
        assert hit["cost_vnd"] == 0
    finally:
        conn.close()


def test_qbank_illustration_planner_dry_run_and_queue(tmp_path: Path) -> None:
    conn = init_db(tmp_path / "qb.db")
    try:
        set_bucket_caps(conn, izumi_vnd=77_547, illustrations_vnd=155_095, experimental_vnd=25_849)
        records = [
            {"level": "N5", "chapter_code": "M01", "topic": "self introduction", "has_image": False},
            {"level": "N4", "chapter_code": "M26", "topic": "doctor appointment", "has_image": False},
            {"level": "N1", "chapter_code": "N1_01", "topic": "abstract economy", "has_image": False},
            {"level": "N5", "chapter_code": "M02", "topic": "already has img", "has_image": True},
        ]
        items = build_qbank_illustration_items(records, level_filter=("N5", "N4"))
        assert len(items) == 2

        dry = plan_qbank_batch(conn, records=records, dry_run=True, base_dir=tmp_path)
        assert dry["status"] == "ok"
        assert dry["items_planned"] == 2
        assert dry["estimate"]["selected_tier_cost_vnd"] == 900
        assert dry["queue"]["dry_run"] is True
        assert conn.execute("SELECT COUNT(*) FROM batch_queue").fetchone()[0] == 0

        applied = plan_qbank_batch(conn, records=records, dry_run=False, base_dir=tmp_path)
        assert len(applied["queue"]["queued_ids"]) == 2
        assert conn.execute("SELECT COUNT(*) FROM batch_queue WHERE status = 'queued'").fetchone()[0] == 2

        # When dedicated to Izumi-only (illustrations cap = 0), QBank planning is blocked
        set_bucket_caps(conn, izumi_vnd=258_491, illustrations_vnd=0, experimental_vnd=0)
        blocked = plan_qbank_batch(conn, records=records, dry_run=False, base_dir=tmp_path)
        assert blocked["status"] == "blocked_izumi_only"
    finally:
        conn.close()
