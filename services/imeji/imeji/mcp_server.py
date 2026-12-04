"""MCP Server for AI agents enforcing the 4-step credit-guardrail flow."""

from __future__ import annotations

import json
import os
import sqlite3
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any, Literal

try:
    from mcp.server.mcpserver import MCPServer
except ImportError:
    from mcp.server.fastmcp import FastMCP as MCPServer  # type: ignore

from .budget import get_budget_status
from .cache import search_assets
from .config import BASE_DIR, DB_PATH, load_styles
from .db import init_db
from .generator import collect_batch_jobs, enqueue_batch_items, estimate_generation_cost, generate_now
from .izumi_sheet import izumi_catalog, plan_izumi_sheet
from .layers import get_layers_dir, validate_layers
from .scenes import import_flow_asset, scan_flow_inbox
from .sd_local import generate_sd_image, sd_status, start_sd_webui, stop_sd_webui


def create_mcp_server(db_path: Path | str | None = None, base_dir: Path | None = None) -> MCPServer:
    target_db = db_path or DB_PATH
    target_base = base_dir or BASE_DIR
    mcp = MCPServer("imeji")

    def _conn() -> sqlite3.Connection:
        return init_db(target_db)

    v2_url = os.environ.get("IMEJI_V2_URL", "http://127.0.0.1:8002").rstrip("/")

    def _v2_http(method: str, path: str, body: dict[str, Any] | None = None, timeout: float = 60.0) -> dict[str, Any] | None:
        url = f"{v2_url}{path}"
        data = json.dumps(body, ensure_ascii=False).encode("utf-8") if body is not None else None
        headers = {"Content-Type": "application/json"} if data is not None else {}
        req = urllib.request.Request(url, data=data, method=method, headers=headers)
        try:
            with urllib.request.urlopen(req, timeout=timeout) as resp:
                return json.loads(resp.read().decode("utf-8"))
        except urllib.error.HTTPError as exc:
            detail = exc.read().decode("utf-8", "replace")[:400]
            raise RuntimeError(f"IMEJI v2 {method} {path} -> HTTP {exc.code}: {detail}") from exc
        except (urllib.error.URLError, OSError):
            return None

    def _v2_store():
        from .v2.config.settings import load_settings
        from .v2.storage.asset_store import AssetStore
        from .v2.storage.db import DatabaseV2

        cfg = load_settings(base_dir=target_base)
        db = DatabaseV2(cfg.db_file)
        db.initialize()
        return cfg, AssetStore(db, cfg.assets_dir)

    @mcp.tool()
    def imeji_search_assets(
        query: str | None = None,
        concept_id: str | None = None,
        asset_type: str | None = None,
        tags: list[str] | None = None,
        jlpt_level: str | None = None,
        style_preset: str | None = None,
    ) -> dict[str, Any]:
        """Search existing approved assets (0 VND). Supports asset_type ('character_full', 'intro', 'outro', 'background', 'illustration')."""
        merged_tags = list(tags or [])
        if jlpt_level and jlpt_level not in merged_tags:
            merged_tags.append(jlpt_level)
        conn = _conn()
        try:
            hits = search_assets(
                conn,
                query=query,
                concept_id=concept_id,
                asset_type=asset_type,
                tags=merged_tags or None,
                style_preset=style_preset,
                limit=5,
            )
            return {"cost_vnd": 0, "count": len(hits), "assets": hits}
        finally:
            conn.close()

    @mcp.tool()
    def imeji_get_izumi_catalog(outfit: str | None = None, include_layers: bool = True) -> dict[str, Any]:
        """List all existing Izumi outfits, expressions, and expression layers (0 VND)."""
        return izumi_catalog(target_base, outfit=outfit, include_layers=include_layers)

    @mcp.tool()
    def imeji_budget_status(month: str | None = None) -> dict[str, Any]:
        """Check monthly spend against the 258,491 VND hard cap and 3 quota buckets (0 VND)."""
        conn = _conn()
        try:
            return get_budget_status(conn, billing_month=month)
        finally:
            conn.close()

    @mcp.tool()
    def imeji_estimate_cost(
        items: list[dict[str, Any]],
        tier: str = "batch_flash",
        bucket: str = "illustrations",
    ) -> dict[str, Any]:
        """Audit generation cost after subtracting 0-VND cache/smart-crop hits; returns a 10-minute estimate_token."""
        conn = _conn()
        try:
            return estimate_generation_cost(
                conn,
                items,
                tier=tier,
                bucket=bucket,
                request_source="mcp",
                create_token=True,
                base_dir=target_base,
            )
        finally:
            conn.close()

    @mcp.tool()
    def imeji_queue_batch(
        items: list[dict[str, Any]],
        estimate_token: str,
        bucket: str = "illustrations",
        tier: str = "batch_flash",
        dry_run: bool = True,
    ) -> dict[str, Any]:
        """Queue missing items into SQLite Batch Queue (-50% cost) without immediate Gemini spend. Defaults to dry_run=True."""
        conn = _conn()
        try:
            return enqueue_batch_items(
                conn,
                items,
                estimate_token=estimate_token,
                bucket=bucket,
                tier=tier,
                request_source="mcp",
                dry_run=dry_run,
                base_dir=target_base,
            )
        finally:
            conn.close()

    @mcp.tool()
    def imeji_generate_now(
        item: dict[str, Any],
        estimate_token: str,
        confirm_spend: bool,
        reason: str,
        bucket: str = "illustrations",
        tier: str = "realtime_flash",
        dry_run: bool = True,
    ) -> dict[str, Any]:
        """Immediate generation (only when urgent). Requires valid estimate_token, confirm_spend=True, and reason."""
        if not reason.strip():
            return {"error_code": "REASON_REQUIRED", "detail": "Provide a clear reason for immediate generation."}
        conn = _conn()
        try:
            res = generate_now(
                conn,
                item,
                estimate_token=estimate_token,
                confirm_spend=confirm_spend,
                bucket=bucket,
                tier=tier,
                request_source="mcp",
                dry_run=dry_run,
                auto_postprocess=True,
                base_dir=target_base,
            )
            if "image_bytes" in res:
                res["image_bytes_len"] = len(res.pop("image_bytes"))
            return res
        finally:
            conn.close()

    @mcp.tool()
    def imeji_collect_batch(job_id: str | None = None, qc_status: str = "pending") -> dict[str, Any]:
        """Poll submitted Gemini Batch jobs, postprocess outputs, and register passed assets into imeji.db (0 VND)."""
        conn = _conn()
        try:
            return collect_batch_jobs(conn, job_id=job_id, qc_status=qc_status, base_dir=target_base)
        finally:
            conn.close()

    @mcp.tool()
    def imeji_plan_izumi_sheet(
        outfit_name: str,
        expressions: list[str],
        background: str = "chroma_green",
        submit_to_batch: bool = True,
    ) -> dict[str, Any]:
        """Plan a multi-expression Izumi sprite sheet (6-9 cells) using refs/ to avoid single-image overhead."""
        conn = _conn()
        try:
            return plan_izumi_sheet(conn, target_base, outfit_name, expressions, background=background,
                                    submit_to_batch=submit_to_batch)
        finally:
            conn.close()

    @mcp.tool()
    def imeji_import_flow(
        file_path: str | None = None,
        category: str = "background",
        scan_inbox: bool = False,
        qc_status: str = "approved",
    ) -> dict[str, Any]:
        """Import Google Flow intro/outro/background (video or image) or scan raw/google_flow/ (0 VND)."""
        conn = _conn()
        try:
            if scan_inbox or not file_path:
                return scan_flow_inbox(conn, qc_status=qc_status, base_dir=target_base)
            return import_flow_asset(
                conn,
                file_path=file_path,
                category=category,  # type: ignore[arg-type]
                qc_status=qc_status,
                base_dir=target_base,
            )
        finally:
            conn.close()

    @mcp.tool()
    def imeji_validate_izumi_layers() -> dict[str, Any]:
        """Validate 5-layer Izumi lip-sync rig (body, outfit, eyes, eyebrows, mouth) against slots.json (0 VND)."""
        return validate_layers(get_layers_dir(target_base))

    @mcp.tool()
    def imeji_system_status() -> dict[str, Any]:
        """Return imeji asset counts, semantic_embeddings count, queue counts, and GEMINI_API_KEY status (0 VND)."""
        conn = _conn()
        try:
            q_rows = conn.execute("SELECT status, COUNT(*) AS cnt FROM batch_queue GROUP BY status").fetchall()
            a_rows = conn.execute("SELECT qc_status, COUNT(*) AS cnt FROM assets GROUP BY qc_status").fetchall()
            emb_cnt = conn.execute("SELECT COUNT(*) FROM semantic_embeddings").fetchone()[0]
            return {
                "status": "ok",
                "gemini_key_loaded": bool(os.environ.get("GEMINI_API_KEY")),
                "embeddings_count": int(emb_cnt),
                "queue_counts": {r["status"]: int(r["cnt"]) for r in q_rows},
                "asset_counts": {r["qc_status"]: int(r["cnt"]) for r in a_rows},
            }
        finally:
            conn.close()

    @mcp.tool()
    def imeji_sd_control(action: str = "status", timeout_s: int = 180) -> dict[str, Any]:
        """Control local Stable Diffusion WebUI: action='status' | 'start' | 'stop' (0 VND)."""
        if action == "start":
            return start_sd_webui(timeout_s=timeout_s, base_dir=target_base)
        if action == "stop":
            return stop_sd_webui(base_dir=target_base)
        return sd_status(base_dir=target_base)

    @mcp.tool()
    def imeji_sd_generate(
        concept_id: str,
        prompt_hint: str = "",
        style_preset: str = "irasutoya_sd15_v1",
        aspect_ratio: str = "16:9",
        auto_start: bool = False,
        auto_stop: bool = False,
        hires_scale: float = 1.0,
    ) -> dict[str, Any]:
        """Resolve 0-VND cache first; on miss generate via local SD WebUI (0 VND) for OpenCut."""
        conn = _conn()
        try:
            return generate_sd_image(
                conn,
                {
                    "concept_id": concept_id,
                    "prompt_hint": prompt_hint,
                    "style_preset": style_preset,
                    "aspect_ratio": aspect_ratio,
                },
                auto_start=auto_start,
                auto_stop=auto_stop,
                hires_scale=hires_scale,
                base_dir=target_base,
            )
        finally:
            conn.close()

    @mcp.tool()
    def imeji_audio_list(
        query: str | None = None,
        kind: str | None = None,
        tag: str | None = None,
        loopable: bool | None = None,
        limit: int = 50,
    ) -> dict[str, Any]:
        """List/search IMEJI v2 audio library (SFX & BGM music loops) at 0 VND."""
        params: dict[str, Any] = {"limit": limit}
        if query:
            params["query"] = query
        if kind:
            params["kind"] = kind
        if tag:
            params["tag"] = tag
        if loopable is not None:
            params["loopable"] = str(loopable).lower()
        res = _v2_http("GET", f"/audio?{urllib.parse.urlencode(params)}", timeout=15.0)
        if res is not None:
            return res
        _cfg, store = _v2_store()
        items = store.list_assets(
            media_kind="audio",
            asset_kind=kind,
            query=query,
            tag=tag,
            loopable=loopable,
            limit=limit,
        )
        return {"count": len(items), "assets": items}

    @mcp.tool()
    def imeji_audio_generate_sfx(
        prompt: str,
        category: Literal["ui", "game_fx", "ambient", "foley"] = "game_fx",
        style_preset: str | None = None,
        duration_sec: float | None = None,
        provider: str | None = None,
        tags: list[str] | None = None,
        format: Literal["ogg", "wav"] | None = None,
        wait: bool = True,
    ) -> dict[str, Any]:
        """Generate local 0-VND SFX via IMEJI v2 (dsp_synth or audioldm2_local)."""
        payload: dict[str, Any] = {
            "prompt": prompt,
            "category": category,
            "tags": tags or [],
            "wait": wait,
        }
        if style_preset:
            payload["style_preset"] = style_preset
        if duration_sec is not None:
            payload["duration_sec"] = duration_sec
        if provider:
            payload["provider"] = provider
        if format:
            payload["format"] = format
        res = _v2_http("POST", "/audio/sfx", payload, timeout=120.0)
        if res is not None:
            return res
        return {
            "error_code": "IMEJI_V2_OFFLINE",
            "detail": f"IMEJI v2 server is not reachable at {v2_url}. Start it with deploy/run_imeji_v2.ps1.",
        }

    @mcp.tool()
    def imeji_audio_generate_music(
        prompt: str,
        style_preset: str | None = None,
        duration_sec: float | None = None,
        bpm: int | None = None,
        lyrics: str = "[Instrumental]",
        loopable: bool | None = True,
        provider: str | None = None,
        tags: list[str] | None = None,
        format: Literal["ogg", "wav"] | None = None,
        wait: bool = False,
    ) -> dict[str, Any]:
        """[DISABLED FOR BGM] Official BGM uses Google Lyria; IMEJI v2 AI audio is for SFX only."""
        del prompt, style_preset, duration_sec, bpm, lyrics, loopable, provider, tags, format, wait
        return {
            "error_code": "BGM_POLICY_DISABLED",
            "detail": (
                "Chính sách đã chốt: dùng các BGM do Google Lyria tạo làm nhạc nền chính thức "
                "(apps/opencut/assets/audio/bgm/lyria_*.mp3). AI tạo âm thanh IMEJI v2 chỉ dùng "
                "để tạo sound effect (hãy gọi imeji_audio_generate_sfx)."
            ),
        }

    @mcp.tool()
    def imeji_audio_job_status(job_id: str) -> dict[str, Any]:
        """Check status of an async IMEJI v2 audio/image job."""
        res = _v2_http("GET", f"/jobs/{urllib.parse.quote(job_id)}", timeout=15.0)
        if res is not None:
            return res
        return {"error_code": "IMEJI_V2_OFFLINE", "detail": f"IMEJI v2 server is not reachable at {v2_url}."}

    @mcp.tool()
    def imeji_audio_delete(asset_id: str) -> dict[str, Any]:
        """Delete an audio asset from the IMEJI v2 library."""
        res = _v2_http("DELETE", f"/audio/{urllib.parse.quote(asset_id)}", timeout=15.0)
        if res is not None:
            return res
        _cfg, store = _v2_store()
        deleted = store.delete_asset(asset_id, media_kind="audio")
        if deleted is None:
            return {"deleted": False, "error_code": "NOT_FOUND", "asset_id": asset_id}
        return deleted

    @mcp.tool()
    def imeji_v2_system_status() -> dict[str, Any]:
        """Check IMEJI v2 engine health, active GPU provider (RTX 5060 Ti 16GB), queue depth, and audio presets."""
        res = _v2_http("GET", "/system/health", timeout=10.0)
        if res is not None:
            return res
        from .v2.config.presets import PresetStore
        from .v2.config.settings import load_settings

        cfg = load_settings(base_dir=target_base)
        presets = PresetStore(cfg.presets_dir)
        return {
            "status": "offline",
            "v2_url": v2_url,
            "audio_presets": presets.list_audio_presets(),
            "image_presets": presets.list_image_presets(),
        }

    @mcp.resource("imeji://audio/presets")
    def res_audio_presets() -> str:
        from .v2.config.presets import PresetStore
        from .v2.config.settings import load_settings

        cfg = load_settings(base_dir=target_base)
        presets = PresetStore(cfg.presets_dir)
        return json.dumps(
            {name: presets.get_audio_preset(name) for name in presets.list_audio_presets()},
            indent=2,
            ensure_ascii=False,
        )

    @mcp.resource("imeji://styles")
    def res_styles() -> str:
        return json.dumps(load_styles(), indent=2, ensure_ascii=False)

    @mcp.resource("imeji://taxonomy/concepts")
    def res_taxonomy() -> str:
        return json.dumps(
            {
                "prefixes": {
                    "vocab:": "Vocabulary illustrations, e.g. vocab:nomu_coffee",
                    "grammar:": "Grammar pattern scenes, e.g. grammar:te_iru_rain",
                    "scene:": "Background or situational scenes, e.g. scene:konbini_night",
                    "intro:": "Google Flow intro videos, e.g. intro:camera_gliding_through_school_gate",
                    "outro:": "Google Flow outro videos, e.g. outro:sunset_street_with_falling_petals",
                    "background:": "Google Flow 16:9 backgrounds, e.g. background:empty_classroom",
                    "izumi:": "Izumi character outfits & expressions, e.g. izumi:izumi_teacher",
                }
            },
            indent=2,
            ensure_ascii=False,
        )

    @mcp.resource("imeji://budget/summary")
    def res_budget_summary() -> str:
        conn = _conn()
        try:
            return json.dumps(get_budget_status(conn), indent=2, ensure_ascii=False)
        finally:
            conn.close()

    return mcp


mcp = create_mcp_server()

if __name__ == "__main__":
    mcp.run()
