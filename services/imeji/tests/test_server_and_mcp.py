"""Integration tests for FastAPI REST server (port 8001) and MCP Server."""

from __future__ import annotations

from pathlib import Path

from fastapi.testclient import TestClient
from PIL import Image

from imeji.budget import set_manual_lock
from imeji.cache import register_asset
from imeji.config import BASE_DIR
from imeji.db import init_db
from imeji.mcp_server import create_mcp_server
from imeji.server import create_app


def test_izumi_manifest_reads_real_outfits(izumi_base_dir: Path) -> None:
    app = create_app(db_path=":memory:", base_dir=izumi_base_dir)
    with TestClient(app) as client:
        resp = client.get("/v1/characters/izumi/manifest")
        assert resp.status_code == 200
        data = resp.json()
        assert data["character"] == "izumi"
        assert set(data["outfits"].keys()) >= {"izumi_winter", "izumi_teacher"}
        winter_files = data["outfits"]["izumi_winter"]
        assert any(f.endswith(".png") for f in winter_files)
        assert any(f.endswith(".webp") for f in winter_files)
        assert len([f for f in winter_files if f.endswith(".png")]) >= 8
        assert "mouth" in data["layers"]["slots"]["slots"]

        ui = client.get("/")
        assert ui.status_code == 200
        assert "Budget Guard" in ui.text


def test_resolve_estimate_queue_duplicate_and_budget_lock(tmp_path: Path) -> None:
    db_file = tmp_path / "api_test.db"
    img_dir = tmp_path / "assets" / "illustrations"
    img_dir.mkdir(parents=True, exist_ok=True)
    Image.new("RGBA", (1600, 900), (60, 120, 180, 255)).save(img_dir / "vocab_nomu_16x9.png")

    conn = init_db(db_file)
    master_id = register_asset(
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

    app = create_app(db_path=db_file, base_dir=tmp_path)
    with TestClient(app) as client:
        # 422 on invalid style preset
        bad = client.post(
            "/v1/assets/resolve",
            json={"concept_id": "vocab:taberu", "style_preset": "unknown_style"},
        )
        assert bad.status_code == 422
        assert bad.json()["error_code"] == "INVALID_STYLE_PRESET"

        # 200 smart crop 0 VND from 16:9 -> 1:1
        hit = client.post(
            "/v1/assets/resolve",
            json={
                "concept_id": "vocab:nomu",
                "style_preset": "minna_flat_v1",
                "aspect_ratio": "1:1",
                "allow_smart_crop": True,
            },
        )
        assert hit.status_code == 200
        assert hit.json()["resolution_source"] == "smart_crop_from_16_9"
        assert hit.json()["cost_vnd"] == 0

        # 202 queued for batch on missing asset
        q1 = client.post(
            "/v1/assets/resolve",
            json={
                "concept_id": "vocab:taberu",
                "style_preset": "minna_flat_v1",
                "aspect_ratio": "16:9",
            },
        )
        assert q1.status_code == 202
        assert q1.json()["error_code"] == "QUEUED_FOR_BATCH"

        # 409 on duplicate in-flight request
        q2 = client.post(
            "/v1/assets/resolve",
            json={
                "concept_id": "vocab:taberu",
                "style_preset": "minna_flat_v1",
                "aspect_ratio": "16:9",
            },
        )
        assert q2.status_code == 409
        assert q2.json()["error_code"] == "IN_FLIGHT_DUPLICATE"

        # Estimate endpoint
        est = client.post(
            "/v1/assets/estimate",
            json={
                "items": [
                    {"concept_id": "vocab:nomu", "style_preset": "minna_flat_v1", "aspect_ratio": "16:9"},
                    {"concept_id": "vocab:kaku", "style_preset": "minna_flat_v1", "aspect_ratio": "16:9"},
                ]
            },
        )
        assert est.status_code == 200
        assert est.json()["cache_hits_0vnd"] == 1
        assert est.json()["need_generation"] == 1
        assert est.json()["estimate_token"].startswith("est_")

        # Budget status & Export anki
        b = client.get("/v1/budget/status")
        assert b.status_code == 200
        assert b.json()["hard_cap_vnd"] == 258491

        exp = client.post("/v1/export/anki?tag=minna-06")
        assert exp.status_code == 200
        assert exp.json()["count"] == 1
        assert Path(exp.json()["bundle_path"]).exists()

        # Manual lock triggers 402 BUDGET_GUARD_LOCKED
        c2 = init_db(db_file)
        set_manual_lock(c2, True)
        c2.close()
        locked = client.post(
            "/v1/assets/resolve",
            json={"concept_id": "vocab:miru", "style_preset": "minna_flat_v1"},
        )
        assert locked.status_code == 402
        assert locked.json()["error_code"] == "BUDGET_GUARD_LOCKED"

        # Review endpoint works on master_id
        rev = client.post(f"/v1/assets/{master_id}/review", json={"action": "approve", "reason": "ok"})
        assert rev.status_code == 200
        assert rev.json()["qc_status"] == "approved"

        # System status endpoint
        sys_st = client.get("/v1/system/status")
        assert sys_st.status_code == 200
        assert sys_st.json()["status"] == "ok"

        # Delete asset endpoint removes DB row and disk file
        del_res = client.delete(f"/v1/assets/{master_id}")
        assert del_res.status_code == 200
        assert del_res.json()["deleted"] is True
        assert not (img_dir / "vocab_nomu_16x9.png").exists()


def test_mcp_server_tools_registered(tmp_path: Path) -> None:
    import asyncio

    mcp = create_mcp_server(db_path=tmp_path / "mcp.db", base_dir=BASE_DIR)
    tools = asyncio.run(mcp.list_tools())
    tool_names = {t.name for t in tools}
    assert {
        "imeji_search_assets",
        "imeji_get_izumi_catalog",
        "imeji_budget_status",
        "imeji_estimate_cost",
        "imeji_queue_batch",
        "imeji_generate_now",
        "imeji_plan_izumi_sheet",
        "imeji_collect_batch",
        "imeji_import_flow",
        "imeji_validate_izumi_layers",
        "imeji_system_status",
    }.issubset(tool_names)


def test_health_batch_queue_and_mcp_tier(tmp_path: Path) -> None:
    from fastapi.testclient import TestClient

    from imeji.server import create_app

    app = create_app(db_path=tmp_path / "srv.db", base_dir=tmp_path)
    with TestClient(app) as client:
        h = client.get("/health")
        assert h.status_code == 200
        assert h.json() == {"status": "ok"}

        item = {
            "concept_id": "izumi:izumi_winter",
            "style_preset": "izumi_chibi_v2",
            "aspect_ratio": "1432x2000",
        }
        est = client.post(
            "/v1/assets/estimate",
            json={"items": [item], "tier": "batch_pro", "bucket": "izumi"},
        )
        assert est.status_code == 200
        tok = est.json()["estimate_token"]

        dry_q = client.post(
            "/v1/batch/queue",
            json={
                "items": [item],
                "estimate_token": tok,
                "bucket": "izumi",
                "tier": "batch_pro",
                "dry_run": True,
            },
        )
        assert dry_q.status_code == 200
        assert dry_q.json()["dry_run"] is True

        real_q = client.post(
            "/v1/batch/queue",
            json={
                "items": [item],
                "estimate_token": tok,
                "bucket": "izumi",
                "tier": "batch_pro",
                "dry_run": False,
            },
        )
        assert real_q.status_code == 200
        assert len(real_q.json()["queued_ids"]) == 1
