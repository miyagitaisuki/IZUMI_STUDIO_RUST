"""Unit tests for SQLite schema, Budget Guard triggers, and 4-step 0-VND cache."""

from __future__ import annotations

import sqlite3
from pathlib import Path

import numpy as np
import pytest
from PIL import Image

from imeji.budget import (
    BudgetGuardError,
    consume_estimate_token,
    create_estimate_token,
    get_budget_status,
    reconcile_budget,
    release_budget,
    reserve_budget,
    set_bucket_caps,
    set_manual_lock,
)
from imeji.cache import (
    add_alias,
    register_asset,
    resolve_alias,
    resolve_asset_0vnd,
    save_embedding,
    search_assets,
)
from imeji.config import HARD_CAP_VND, load_styles
from imeji.db import init_db


@pytest.fixture()
def conn(tmp_path: Path):
    db_file = tmp_path / "test_imeji.db"
    c = init_db(db_file)
    yield c
    c.close()


def test_sqlite_pragmas_and_styles(conn: sqlite3.Connection) -> None:
    jm = conn.execute("PRAGMA journal_mode;").fetchone()[0]
    fk = conn.execute("PRAGMA foreign_keys;").fetchone()[0]
    assert jm.lower() == "wal"
    assert fk == 1

    styles = load_styles()
    assert "minna_flat_v1" in styles
    assert "izumi_chibi_v2" in styles


def test_budget_bucket_cap_release_and_warning_80(conn: sqlite3.Connection) -> None:
    month = "2026-11"
    # Default new month must be izumi-only (258,491 / 0 / 0)
    default_st = get_budget_status(conn, "2099-01")
    assert default_st["buckets"]["izumi"]["cap_vnd"] == 258_491
    assert default_st["buckets"]["illustrations"]["cap_vnd"] == 0
    assert default_st["buckets"]["experimental"]["cap_vnd"] == 0

    set_bucket_caps(conn, izumi_vnd=77_547, illustrations_vnd=155_095, experimental_vnd=25_849, billing_month=month)
    # Reserve 25,000 VND in experimental (cap 25,849)
    reserve_budget(
        conn,
        bucket="experimental",
        amount_vnd=25_000,
        provider_model="gemini-2.5-flash-image",
        api_mode="batch",
        request_source="test",
        billing_month=month,
    )
    # Exceeding experimental bucket cap (25,849) must fail
    with pytest.raises(BudgetGuardError) as exc_info:
        reserve_budget(
            conn,
            bucket="experimental",
            amount_vnd=1_000,
            provider_model="gemini-2.5-flash-image",
            api_mode="batch",
            request_source="test",
            billing_month=month,
        )
    assert exc_info.value.error_code == "BUDGET_GUARD_BUCKET_CAP"

    # Release refunds immediately
    release_budget(conn, bucket="experimental", amount_vnd=5_000, request_source="test", billing_month=month)
    status = get_budget_status(conn, month)
    assert status["buckets"]["experimental"]["used_vnd"] == 20_000

    # Push total spend >= 80% (206,793 VND): 20,000 + 150,000 + 40,000 = 210,000
    reserve_budget(
        conn,
        bucket="illustrations",
        amount_vnd=150_000,
        provider_model="gemini-2.5-flash-image",
        api_mode="batch",
        request_source="opencut",
        billing_month=month,
    )
    reserve_budget(
        conn,
        bucket="izumi",
        amount_vnd=40_000,
        provider_model="gemini-3-pro-image-preview",
        api_mode="realtime",
        request_source="webui",
        billing_month=month,
    )
    status = get_budget_status(conn, month)
    assert status["used_vnd"] == 210_000
    assert status["warning_80_triggered"] is True
    assert status["blocked"] is False


def test_budget_hard_cap_trigger_and_manual_lock(conn: sqlite3.Connection) -> None:
    month = "2026-11"
    set_bucket_caps(conn, izumi_vnd=77_547, illustrations_vnd=155_095, experimental_vnd=25_849, billing_month=month)
    reserve_budget(
        conn,
        bucket="illustrations",
        amount_vnd=155_095,
        provider_model="gemini-2.5-flash-image",
        api_mode="batch",
        request_source="opencut",
        billing_month=month,
    )
    reserve_budget(
        conn,
        bucket="izumi",
        amount_vnd=77_547,
        provider_model="gemini-3-pro-image-preview",
        api_mode="batch",
        request_source="webui",
        billing_month=month,
    )
    reserve_budget(
        conn,
        bucket="experimental",
        amount_vnd=25_849,
        provider_model="gemini-2.5-flash-image",
        api_mode="batch",
        request_source="test",
        billing_month=month,
    )

    status = get_budget_status(conn, month)
    assert status["used_vnd"] == HARD_CAP_VND
    assert status["remaining_vnd"] == 0
    assert status["blocked"] is True

    # Even direct raw SQL insert must be aborted by SQLite trigger trg_budget_hard_cap
    with pytest.raises(sqlite3.IntegrityError, match="BUDGET_GUARD_HARD_CAP"):
        conn.execute(
            """
            INSERT INTO budget_ledger (
                billing_month, bucket, entry_type, amount_vnd, request_source
            ) VALUES (?, 'illustrations', 'reserve', 1, 'bypass_attempt')
            """,
            (month,),
        )

    # Reconcile negative delta frees budget, manual_lock blocks even with remaining funds
    reconcile_budget(conn, bucket="experimental", delta_vnd=-5_000, billing_month=month)
    set_manual_lock(conn, True, month)
    with pytest.raises(BudgetGuardError) as exc_lock:
        reserve_budget(
            conn,
            bucket="experimental",
            amount_vnd=1_000,
            provider_model="gemini-2.5-flash-image",
            api_mode="batch",
            request_source="test",
            billing_month=month,
        )
    assert exc_lock.value.error_code == "BUDGET_GUARD_MANUAL_LOCK"


def test_estimate_token_lifecycle(conn: sqlite3.Connection) -> None:
    tok = create_estimate_token(
        conn,
        items=[{"concept_id": "vocab:nomu", "ratio": "16:9"}],
        tier="batch_flash",
        bucket="illustrations",
        estimated_cost_vnd=450,
        request_source="mcp",
    )
    row = consume_estimate_token(conn, tok["estimate_token"])
    assert row["estimated_cost_vnd"] == 450

    with pytest.raises(BudgetGuardError) as exc_used:
        consume_estimate_token(conn, tok["estimate_token"])
    assert exc_used.value.error_code == "ESTIMATE_TOKEN_CONSUMED"

    big_tok = create_estimate_token(
        conn,
        items=[{"concept_id": "vocab:taberu", "ratio": "16:9"}],
        tier="realtime_pro",
        bucket="illustrations",
        estimated_cost_vnd=20_000,
        request_source="mcp",
    )
    with pytest.raises(BudgetGuardError) as exc_limit:
        consume_estimate_token(conn, big_tok["estimate_token"])
    assert exc_limit.value.error_code == "PER_CALL_LIMIT_EXCEEDED"


def test_4_step_0vnd_resolver_alias_exact_smartcrop_semantic(conn: sqlite3.Connection, tmp_path: Path) -> None:
    # Create a real 16:9 master image on disk
    master_dir = tmp_path / "assets" / "illustrations"
    master_dir.mkdir(parents=True, exist_ok=True)
    master_png = master_dir / "vocab_nomu_coffee_16x9.png"
    Image.new("RGBA", (1600, 900), (120, 180, 220, 255)).save(master_png, format="PNG")

    master_id = register_asset(
        conn,
        concept_id="vocab:nomu_coffee",
        asset_type="illustration",
        style_preset="minna_flat_v1",
        aspect_ratio="16:9",
        derivation_method="generated_batch_flash",
        prompt_used="Student drinking hot coffee in quiet cafe",
        png_relpath="assets/illustrations/vocab_nomu_coffee_16x9.png",
        width=1600,
        height=900,
        qc_status="approved",
        tags=["N5", "minna-06", "verb"],
    )
    add_alias(conn, "uống cà phê", "vocab:nomu_coffee", source_system="opencut")
    save_embedding(
        conn,
        asset_id=master_id,
        concept_id="vocab:nomu_coffee",
        style_preset="minna_flat_v1",
        source_text="Sinh viên uống cà phê nóng",
        vector=np.array([1.0, 0.2, 0.0, 0.0], dtype=np.float32),
    )

    # Step 1 & 2: Alias + Exact hash -> 0 VND
    hit1 = resolve_asset_0vnd(
        conn,
        concept_id="  Uống Cà Phê ",
        style_preset="minna_flat_v1",
        aspect_ratio="16:9",
        base_dir=tmp_path,
    )
    assert hit1 is not None
    assert hit1["resolution_source"] == "exact_hash"
    assert hit1["cost_vnd"] == 0
    assert hit1["asset"]["asset_id"] == master_id

    # Step 3: Smart crop 16:9 -> 1:1 (0 VND, creates child record + files)
    hit2 = resolve_asset_0vnd(
        conn,
        concept_id="vocab:nomu_coffee",
        style_preset="minna_flat_v1",
        aspect_ratio="1:1",
        base_dir=tmp_path,
    )
    assert hit2 is not None
    assert hit2["resolution_source"] == "smart_crop_from_16_9"
    assert hit2["cost_vnd"] == 0
    assert hit2["asset"]["parent_asset_id"] == master_id
    assert hit2["asset"]["width"] == 900
    assert hit2["asset"]["height"] == 900
    assert (tmp_path / hit2["asset"]["webp_relpath"]).exists()

    # Step 4: Semantic Cache hit (>= 0.85) + auto-alias registration
    hit3 = resolve_asset_0vnd(
        conn,
        concept_id="scene:drink_latte",
        style_preset="minna_flat_v1",
        aspect_ratio="16:9",
        query_embedding=np.array([0.99, 0.21, 0.0, 0.0], dtype=np.float32),
        source_system="qbank",
        base_dir=tmp_path,
    )
    assert hit3 is not None
    assert hit3["resolution_source"] == "semantic_cache"
    assert hit3["similarity"] >= 0.85
    assert resolve_alias(conn, "scene:drink_latte") == "vocab:nomu_coffee"

    # Search by tag
    found = search_assets(conn, tags=["minna-06"], style_preset="minna_flat_v1")
    assert len(found) == 1
    assert found[0]["asset_id"] == master_id
