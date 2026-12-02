"""End-to-end FastAPI integration tests for IMEJI v2 REST APIs (/image/*, /audio/*, /jobs/*, /system/*)."""

from __future__ import annotations

import time
from pathlib import Path

import pytest
from fastapi.testclient import TestClient

from imeji.v2.api.app import create_v2_app
from imeji.v2.config.settings import ImejiV2Settings


def _make_test_settings(tmp_path: Path) -> ImejiV2Settings:
    repo_root = Path(__file__).resolve().parents[2]
    cfg = ImejiV2Settings(base_dir=repo_root)
    cfg.storage.assets_root = str(tmp_path / "assets")
    cfg.storage.db_path = str(tmp_path / "assets" / "metadata" / "imeji_v2.db")
    cfg.providers.default_image = "mock_image"
    cfg.providers.default_sfx = "dsp_synth"
    cfg.providers.default_music = "mock_audio"
    cfg.scheduler.max_queue_size = 10
    return cfg


def test_single_worker_guard(monkeypatch: pytest.MonkeyPatch, tmp_path: Path):
    monkeypatch.setenv("WEB_CONCURRENCY", "2")
    with pytest.raises(RuntimeError, match="WEB_CONCURRENCY"):
        create_v2_app(settings=_make_test_settings(tmp_path))


def test_image_endpoints_cache_batch_and_delete(tmp_path: Path):
    app = create_v2_app(settings=_make_test_settings(tmp_path))
    with TestClient(app) as client:
        # Health
        h = client.get("/system/health")
        assert h.status_code == 200
        assert h.json()["status"] == "ok"

        # 1) Generate 128x128 pixel art icon with LoRA
        payload = {
            "prompt": "red ruby health potion bottle",
            "width": 128,
            "height": 128,
            "asset_kind": "pixel_art",
            "style_preset": "pixel_art_16bit",
            "loras": [{"name": "pixel_art_v1", "weight": 0.8}],
            "seed": 42,
            "wait": True,
        }
        r1 = client.post("/image/generate", json=payload)
        assert r1.status_code == 200
        d1 = r1.json()
        assert d1["status"] == "completed"
        assert d1["cache_hit"] is False
        assert d1["width"] == 128 and d1["height"] == 128
        aid = d1["asset_id"]

        # 2) Identical request hits exact cache (0 GPU)
        r2 = client.post("/image/generate", json=payload)
        assert r2.status_code == 200
        assert r2.json()["cache_hit"] is True
        assert r2.json()["asset_id"] == aid

        # 3) Similar prompt ("blue sapphire mana potion") MUST NOT false-match when semantic_reuse defaults to False
        r3 = client.post("/image/generate", json={**payload, "prompt": "blue sapphire mana potion bottle"})
        assert r3.status_code == 200
        assert r3.json()["cache_hit"] is False
        assert r3.json()["asset_id"] != aid

        # 4) GET binary, thumbnail, and ?meta=true
        assert client.get(f"/image/{aid}").headers["content-type"] == "image/png"
        assert client.get(f"/image/{aid}?thumb=true").headers["content-type"] == "image/webp"
        meta = client.get(f"/image/{aid}?meta=true")
        assert meta.status_code == 200 and meta.json()["asset_id"] == aid

        # 5) POST /image/batch + poll /jobs/batch/{id}
        rb = client.post(
            "/image/batch",
            json={
                "defaults": {"width": 256, "height": 256, "style_preset": "rpg_icon", "seed": 7},
                "items": [
                    {"key": "shield", "prompt": "wooden round shield"},
                    {"key": "helmet", "prompt": "iron knight helmet"},
                ],
            },
        )
        assert rb.status_code == 202
        batch_id = rb.json()["batch_id"]
        for _ in range(30):
            bs = client.get(f"/jobs/batch/{batch_id}").json()
            if bs["completed"] == 2:
                break
            time.sleep(0.05)
        assert bs["completed"] == 2

        # 6) DELETE /image/{id}
        rd = client.delete(f"/image/{aid}")
        assert rd.status_code == 200 and rd.json()["deleted"] is True
        assert client.get(f"/image/{aid}").status_code == 404


def test_audio_sfx_music_and_system_controls(tmp_path: Path):
    app = create_v2_app(settings=_make_test_settings(tmp_path))
    with TestClient(app) as client:
        # 1) SFX via 0-VRAM dsp_synth
        rs = client.post(
            "/audio/sfx",
            json={"prompt": "crisp UI button click", "category": "ui", "duration_sec": 0.3, "seed": 11, "wait": True},
        )
        assert rs.status_code == 200
        sd = rs.json()
        assert sd["kind"] == "sfx"
        assert sd["provider"] == "dsp_synth"
        sfx_id = sd["asset_id"]
        assert client.get(f"/audio/{sfx_id}").status_code == 200
        assert client.get(f"/audio/{sfx_id}?waveform=true").headers["content-type"] == "image/png"
        assert client.get(f"/audio/{sfx_id}?meta=true").json()["asset_id"] == sfx_id

        # 2) Music duration validation (must be 10..20s)
        bad = client.post("/audio/music", json={"prompt": "too short", "duration_sec": 5.0})
        assert bad.status_code == 422

        # 3) 12s seamless loop music (async 202 -> poll /jobs/{id})
        rm = client.post(
            "/audio/music",
            json={
                "prompt": "fantasy tavern loop",
                "style_preset": "bgm_fantasy",
                "duration_sec": 12.0,
                "loopable": True,
                "seed": 777,
                "wait": False,
            },
        )
        assert rm.status_code == 202
        jid = rm.json()["job_id"]
        for _ in range(40):
            js = client.get(f"/jobs/{jid}").json()
            if js["status"] == "completed":
                break
            time.sleep(0.05)
        assert js["status"] == "completed"
        music_id = js["asset_id"]
        m_meta = client.get(f"/audio/{music_id}?meta=true").json()
        assert m_meta["loopable"] is True
        assert 11500 <= m_meta["duration_ms"] <= 12500

        # 4) System unload & GC (seed an orphan file to verify GC cleanup)
        un = client.post("/system/unload")
        assert un.status_code == 200 and un.json()["active_gpu_provider"] is None

        orphan = tmp_path / "assets" / "images" / "orphan_test.png"
        orphan.write_bytes(b"ORPHAN_BYTES")
        gc = client.post("/system/gc", json={"max_cache_mb": 0, "delete_orphans": True, "dry_run": False})
        assert gc.status_code == 200 and gc.json()["removed_orphan_files"] >= 1
        assert not orphan.exists()

        # 5) Delete audio
        assert client.delete(f"/audio/{music_id}").status_code == 200
        assert client.get(f"/audio/{music_id}").status_code == 404


def test_v2_audio_library_and_webui(tmp_path: Path) -> None:
    app = create_v2_app(settings=_make_test_settings(tmp_path))
    with TestClient(app) as client:
        ui = client.get("/")
        assert ui.status_code == 200
        assert "Thư Viện" in ui.text and "/audio" in ui.text

        # Generate one SFX and one music asset
        sfx = client.post(
            "/audio/sfx",
            json={"prompt": "menu button click", "provider": "dsp_synth", "seed": 11, "tags": ["ui"]},
        )
        assert sfx.status_code == 200
        mus = client.post(
            "/audio/music",
            json={"prompt": "calm study beat", "duration_sec": 10.0, "loopable": True, "seed": 22, "wait": True},
        )
        assert mus.status_code == 200

        all_res = client.get("/audio").json()
        assert all_res["count"] == 2

        sfx_only = client.get("/audio?kind=sfx&tag=ui").json()
        assert sfx_only["count"] == 1
        assert sfx_only["assets"][0]["asset_kind"] == "sfx"

        loop_only = client.get("/audio?kind=music&loopable=true&query=study").json()
        assert loop_only["count"] == 1
        assert loop_only["assets"][0]["loopable"] is True

