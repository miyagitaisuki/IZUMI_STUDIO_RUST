"""Unit tests for IMEJI v2 SQLite WAL database, atomic AssetStore, CacheManager, and GC."""

from __future__ import annotations

import json
from pathlib import Path

from imeji.v2.storage import AssetStore, CacheManager, DatabaseV2
from imeji.v2.storage.cache_manager import compute_exact_hash


def test_db_v2_wal_and_atomic_save_delete(tmp_path: Path):
    assets_root = tmp_path / "assets"
    db = DatabaseV2(assets_root / "metadata" / "imeji_v2.db")
    db.initialize()

    conn = db.connect()
    try:
        mode = conn.execute("PRAGMA journal_mode;").fetchone()[0]
        assert str(mode).lower() == "wal"
    finally:
        conn.close()

    store = AssetStore(db, assets_root)
    exact = compute_exact_hash({"prompt": "iron sword", "seed": 42})
    saved = store.save_asset(
        media_kind="image",
        asset_kind="icon",
        exact_hash=exact,
        provider="mock_image",
        model="sd15_fp16",
        style_preset="pixel_art_16bit",
        prompt="iron sword",
        negative_prompt="blurry",
        seed_used=42,
        file_bytes_data=b"PNG_DATA_1234",
        fmt="png",
        mime_type="image/png",
        thumb_bytes_data=b"WEBP_THUMB",
        thumb_ext="webp",
        width=128,
        height=128,
        tags=["rpg", "weapon"],
        meta={"transparent_bg": True},
    )

    aid = saved["asset_id"]
    assert aid.startswith("img_")
    assert (assets_root / saved["file_relpath"]).is_file()
    assert (assets_root / saved["thumb_relpath"]).is_file()
    sidecar = assets_root / saved["sidecar_relpath"]
    assert sidecar.is_file()
    assert json.loads(sidecar.read_text(encoding="utf-8"))["seed_used"] == 42

    # Bump usage
    fetched = store.get_asset(aid, media_kind="image", bump_usage=True)
    assert fetched is not None
    assert fetched["usage_count"] == 2

    # Delete removes files + DB row
    deleted = store.delete_asset(aid, media_kind="image")
    assert deleted is not None and deleted["deleted"] is True
    assert deleted["freed_bytes"] > 0
    assert not (assets_root / saved["file_relpath"]).exists()
    assert store.get_asset(aid) is None


def test_cache_exact_raw_and_gc_orphans(tmp_path: Path):
    assets_root = tmp_path / "assets"
    db = DatabaseV2(assets_root / "metadata" / "imeji_v2.db")
    store = AssetStore(db, assets_root)
    cache = CacheManager(db, assets_root, semantic_threshold=0.90)

    exact_red = compute_exact_hash({"prompt": "red health potion bottle", "seed": 1})
    saved = store.save_asset(
        media_kind="image",
        asset_kind="icon",
        exact_hash=exact_red,
        provider="mock_image",
        model="sd15_fp16",
        style_preset="rpg_icon",
        prompt="red health potion bottle",
        negative_prompt="",
        seed_used=1,
        file_bytes_data=b"RED_POTION_BYTES",
        fmt="png",
        mime_type="image/png",
        width=128,
        height=128,
    )
    cache.index_embedding(
        asset_id=saved["asset_id"],
        media_kind="image",
        style_preset="rpg_icon",
        source_text="red health potion bottle",
    )

    # Exact hit
    hit = cache.lookup_exact(exact_red, "image")
    assert hit is not None and hit["asset_id"] == saved["asset_id"]

    # Raw intermediate blob stored in assets/cache/{sha[:2]}/{sha}.bin
    raw_key = compute_exact_hash({"raw": "blob_1"})
    rel = cache.put_raw_blob(raw_key, b"X" * 2048)
    assert rel.startswith("cache/")
    assert cache.get_raw_blob(raw_key) == b"X" * 2048

    # Create an orphan file in assets/images/
    orphan = assets_root / "images" / "orphan_leftover.png"
    orphan.write_bytes(b"ORPHAN")

    # Dry run does not delete
    dry = store.run_gc(max_cache_mb=0, delete_orphans=True, dry_run=True)
    assert dry["evicted_cache_entries"] == 1
    assert dry["removed_orphan_files"] == 1
    assert orphan.exists()

    # Real GC evicts cache blob and orphan, but keeps tracked asset intact
    gc_res = store.run_gc(max_cache_mb=0, delete_orphans=True, dry_run=False)
    assert gc_res["evicted_cache_entries"] == 1
    assert gc_res["removed_orphan_files"] == 1
    assert not orphan.exists()
    assert (assets_root / saved["file_relpath"]).is_file()
