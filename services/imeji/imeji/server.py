# DEPRECATED (Phase 1B): imeji v1 (:8001) is disabled by default in hub/izumi/registry.py.
# Use imeji_v2 (:8002, imeji.v2.api.app:app) instead. Kept for 1-cycle rollback safety.
"""FastAPI REST server (port 8001) implementing Resolve-First, Batch-Default, Guard-Always."""

from __future__ import annotations

import importlib.util
import io
import json
import os
import sqlite3
import zipfile
from contextlib import asynccontextmanager
from pathlib import Path
from typing import Any, Literal

from fastapi import Depends, FastAPI, HTTPException, Query
from fastapi.responses import FileResponse, HTMLResponse, JSONResponse, Response
from pydantic import BaseModel, Field

from .budget import BudgetGuardError, get_budget_status
from .cache import (
    compute_exact_hash,
    resolve_alias,
    resolve_asset_0vnd,
    search_assets,
)
from .config import BASE_DIR, DB_PATH
from .db import init_db, new_id
from .embeddings import compute_text_embedding
from .generator import (
    PRICE_VND_PER_IMAGE,
    GeneratorError,
    collect_batch_jobs,
    enqueue_batch_items,
    estimate_generation_cost,
    generate_now,
    submit_batch_queue,
    validate_style_preset,
)
from .izumi_sheet import izumi_catalog, plan_izumi_sheet
from .layers import compose_izumi_frame, get_layers_dir, validate_layers
from .scenes import import_flow_asset, scan_flow_inbox
from .sd_local import generate_sd_image, sd_status, start_sd_webui, stop_sd_webui
from .webui import render_webui


class ResolveRequest(BaseModel):
    concept_id: str
    prompt_hint: str = ""
    style_preset: str
    aspect_ratio: str = "16:9"
    variant_key: str = "default"
    tags: list[str] = Field(default_factory=list)
    semantic_threshold: float = 0.85
    policy: Literal["cache_only", "reuse_or_queue", "reuse_or_generate"] = "reuse_or_queue"
    bucket: Literal["illustrations", "izumi", "experimental"] = "illustrations"
    allow_smart_crop: bool = True
    idempotency_key: str | None = None


class EstimateItem(BaseModel):
    concept_id: str
    prompt_hint: str = ""
    style_preset: str
    aspect_ratio: str = "16:9"
    variant_key: str = "default"
    allow_smart_crop: bool = True


class EstimateRequest(BaseModel):
    items: list[EstimateItem]
    tier: Literal["batch_flash", "batch_pro", "realtime_flash", "realtime_pro"] = "batch_flash"
    bucket: Literal["illustrations", "izumi", "experimental"] = "illustrations"
    request_source: str = "opencut"


class BatchSubmitRequest(BaseModel):
    bucket: Literal["illustrations", "izumi", "experimental"] | None = None
    limit: int = 50
    dry_run: bool = True
    request_source: str = "system"


class BatchQueueRequest(BaseModel):
    items: list[dict[str, Any]]
    estimate_token: str
    bucket: Literal["illustrations", "izumi", "experimental"] = "illustrations"
    tier: Literal["batch_flash", "batch_pro", "realtime_flash", "realtime_pro"] = "batch_flash"
    request_source: str = "ptc"
    dry_run: bool = True


class PlanSheetRequest(BaseModel):
    outfit_name: str
    expressions: list[str] = Field(min_length=1, max_length=9)
    background: str = "chroma_green"
    submit_to_batch: bool = True
    request_source: str = "opencut"


class GenerateNowRequest(BaseModel):
    item: dict[str, Any]
    estimate_token: str
    confirm_spend: bool
    reason: str = Field(min_length=1)
    bucket: Literal["illustrations", "izumi", "experimental"] = "illustrations"
    tier: Literal["batch_flash", "batch_pro", "realtime_flash", "realtime_pro"] = "realtime_flash"
    request_source: str = "opencut"
    dry_run: bool = True


class ReviewRequest(BaseModel):
    action: Literal["approve", "reject"]
    reason: str = ""


class FlowImportRequest(BaseModel):
    scan_inbox: bool = False
    file_path: str | None = None
    category: Literal["intro", "outro", "background"] = "background"
    concept_id: str | None = None
    tags: list[str] = Field(default_factory=list)
    qc_status: Literal["pending", "approved"] = "approved"


class SDGenerateRequest(BaseModel):
    concept_id: str
    prompt_hint: str = ""
    style_preset: str = "irasutoya_sd15_v1"
    aspect_ratio: str = "16:9"
    variant_key: str = "default"
    tags: list[str] = Field(default_factory=list)
    auto_start: bool = False
    auto_stop: bool = False
    hires_scale: float = 1.0
    qc_status: Literal["pending", "approved"] = "approved"
    seed: int = -1


def create_app(db_path: Path | str | None = None, base_dir: Path | None = None) -> FastAPI:
    target_db = db_path or DB_PATH
    target_base = base_dir or BASE_DIR
    state: dict[str, Any] = {}

    @asynccontextmanager
    async def lifespan(_app: FastAPI):
        if str(target_db) == ":memory:":
            state["conn"] = init_db(target_db)
        else:
            c = init_db(target_db)
            c.close()
        yield
        conn: sqlite3.Connection | None = state.get("conn")
        if conn is not None:
            conn.close()

    app = FastAPI(title="imeji Asset Server", version="0.1.0", lifespan=lifespan)

    def get_conn():
        if str(target_db) == ":memory:":
            conn = state.get("conn")
            if conn is None:
                conn = init_db(target_db)
                state["conn"] = conn
            yield conn
            return
        conn = init_db(target_db)
        try:
            yield conn
        finally:
            conn.close()

    @app.exception_handler(BudgetGuardError)
    async def _budget_error_handler(_req, exc: BudgetGuardError):
        return JSONResponse(
            status_code=exc.status_code,
            content={"error_code": exc.error_code, "detail": str(exc)},
        )

    @app.exception_handler(GeneratorError)
    async def _generator_error_handler(_req, exc: GeneratorError):
        return JSONResponse(
            status_code=exc.status_code,
            content={"error_code": exc.error_code, "detail": str(exc)},
        )

    @app.get("/health")
    def health():
        return {"status": "ok"}

    @app.get("/", response_class=HTMLResponse)
    def web_ui():
        return HTMLResponse(content=render_webui())

    @app.get("/v1/assets/search", summary="Tìm tài sản hình ảnh đã có trong imeji.db theo từ khóa, concept, loại, tag, style, trạng thái QC (miễn phí)")
    def api_search_assets(
        query: str | None = None,
        concept_id: str | None = None,
        asset_type: str | None = None,
        tags: str | None = Query(default=None, description="Comma-separated tags"),
        style_preset: str | None = None,
        qc_status: str = "approved",
        limit: int = 10,
        conn: sqlite3.Connection = Depends(get_conn),
    ):
        tag_list = [t.strip() for t in tags.split(",") if t.strip()] if tags else None
        results = search_assets(
            conn,
            query=query,
            concept_id=concept_id,
            asset_type=asset_type,
            tags=tag_list,
            style_preset=style_preset,
            qc_status=qc_status,
            limit=limit,
        )
        return {"count": len(results), "assets": results}

    def _resolve_safe_path(rel: str) -> Path:
        base_resolved = target_base.resolve()
        candidate = (base_resolved / rel).resolve()
        if base_resolved not in candidate.parents and candidate != base_resolved:
            raise HTTPException(status_code=400, detail="Invalid asset path.")
        return candidate

    @app.get("/v1/assets/{asset_id}/file", summary="Tải file ảnh của một tài sản (chọn định dạng, tỉ lệ khung)")
    def api_get_asset_file(
        asset_id: str,
        format: Literal["webp", "png", "video"] = "webp",
        ratio: str | None = None,
        conn: sqlite3.Connection = Depends(get_conn),
    ):
        row = conn.execute("SELECT * FROM assets WHERE asset_id = ?", (asset_id,)).fetchone()
        if row is None:
            raise HTTPException(status_code=404, detail="Asset not found.")

        target_row = dict(row)
        if ratio and ratio != row["aspect_ratio"]:
            resolved = resolve_asset_0vnd(
                conn,
                concept_id=row["concept_id"],
                style_preset=row["style_preset"],
                aspect_ratio=ratio,
                variant_key=row["variant_key"],
                allow_smart_crop=True,
                base_dir=target_base,
            )
            if resolved is not None:
                target_row = resolved["asset"]

        if format == "video":
            rel = target_row.get("media_relpath")
            if not rel:
                raise HTTPException(status_code=404, detail="Video file not recorded for this asset.")
            vpath = _resolve_safe_path(str(rel))
            if not vpath.exists():
                raise HTTPException(status_code=404, detail=f"File missing on disk: {rel}")
            return FileResponse(vpath, media_type=target_row.get("mime_type") or "video/mp4")

        rel = target_row.get("webp_relpath") if format == "webp" else target_row.get("png_relpath")
        if not rel:
            rel = target_row.get("png_relpath") or target_row.get("webp_relpath") or target_row.get("media_relpath")
        if not rel:
            raise HTTPException(status_code=404, detail="Asset file path not recorded.")

        file_path = _resolve_safe_path(str(rel))
        if not file_path.exists():
            raise HTTPException(status_code=404, detail=f"File missing on disk: {rel}")

        media_type = "image/webp" if file_path.suffix.lower() == ".webp" else "image/png"
        return FileResponse(file_path, media_type=media_type)

    @app.get("/v1/characters/izumi/manifest", summary="Danh mục nhân vật Izumi: trang phục, biểu cảm, các lớp ghép (miễn phí)")
    def api_izumi_manifest():
        izumi_root = target_base / "assets" / "characters" / "izumi"
        outfits_dir = izumi_root / "outfits"
        layers_dir = izumi_root / "layers"

        outfits: dict[str, list[str]] = {}
        if outfits_dir.exists():
            for d in sorted(outfits_dir.iterdir()):
                if d.is_dir():
                    files = sorted(f.name for f in d.iterdir() if f.is_file() and f.suffix.lower() in {".png", ".webp"})
                    outfits[d.name] = files

        layers: dict[str, Any] = {}
        slots_file = layers_dir / "slots.json"
        if slots_file.exists():
            layers["slots"] = json.loads(slots_file.read_text(encoding="utf-8"))
        if layers_dir.exists():
            layers["files"] = sorted(
                f.relative_to(layers_dir).as_posix()
                for f in layers_dir.rglob("*")
                if f.is_file() and f.suffix.lower() in {".png", ".webp"}
            )

        return {"character": "izumi", "outfits": outfits, "layers": layers}

    @app.get("/v1/characters/izumi/catalog",
             summary="Mọi trang phục, biểu cảm và lớp ghép của Izumi đang có (lọc theo trang phục; miễn phí)")
    def api_izumi_catalog(outfit: str | None = None, include_layers: bool = True):
        return izumi_catalog(target_base, outfit=outfit, include_layers=include_layers)

    @app.post("/v1/characters/izumi/sheet",
              summary="Lập kế hoạch sprite sheet Izumi 1-9 biểu cảm cho một trang phục: ước tính chi phí, tùy chọn xếp hàng lô")
    def api_plan_izumi_sheet(req: PlanSheetRequest, conn: sqlite3.Connection = Depends(get_conn)):
        return plan_izumi_sheet(conn, target_base, req.outfit_name, req.expressions, background=req.background,
                                submit_to_batch=req.submit_to_batch, request_source=req.request_source)

    @app.post("/v1/generate/now",
              summary="Sinh ảnh Gemini ngay (chỉ khi gấp, tốn tiền): cần estimate_token, confirm_spend=true và lý do; "
                      "mặc định dry_run")
    def api_generate_now(req: GenerateNowRequest, conn: sqlite3.Connection = Depends(get_conn)):
        res = generate_now(
            conn, req.item, estimate_token=req.estimate_token, confirm_spend=req.confirm_spend, bucket=req.bucket,
            tier=req.tier, request_source=req.request_source, dry_run=req.dry_run, auto_postprocess=True,
            base_dir=target_base,
        )
        if "image_bytes" in res:
            res["image_bytes_len"] = len(res.pop("image_bytes"))
        return res

    @app.get("/v1/characters/izumi/layers/validate", summary="Kiểm bộ 5 lớp ghép Izumi (body, outfit, eyes, eyebrows, mouth) theo slots.json")
    def api_validate_izumi_layers():
        return validate_layers(get_layers_dir(target_base))

    @app.get("/v1/characters/izumi/compose", summary="Ghép một ảnh Izumi từ các lớp (body, outfit, mắt, lông mày, miệng)")
    def api_compose_izumi(
        body: str = "default",
        outfit: str | None = None,
        eyes: str = "open",
        eyebrows: str = "neutral",
        mouth: str = "closed",
        format: Literal["png", "webp"] = "webp",
    ):
        try:
            img = compose_izumi_frame(
                get_layers_dir(target_base),
                body=body,
                outfit=outfit,
                eyes=eyes,
                eyebrows=eyebrows,
                mouth=mouth,
            )
        except (ValueError, FileNotFoundError) as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        buf = io.BytesIO()
        if format == "png":
            img.save(buf, format="PNG")
            media = "image/png"
        else:
            img.save(buf, format="WEBP", quality=88)
            media = "image/webp"
        return Response(content=buf.getvalue(), media_type=media)

    @app.post("/v1/assets/resolve", summary="Resolve-First: tìm tài sản có sẵn khớp yêu cầu; chỉ khi không có mới đề xuất sinh mới (kèm ước tính chi phí)")
    def api_resolve_asset(req: ResolveRequest, conn: sqlite3.Connection = Depends(get_conn)):
        validate_style_preset(req.style_preset)
        q_vec, _ = compute_text_embedding(f"{req.concept_id} {req.prompt_hint}".strip())
        hit = resolve_asset_0vnd(
            conn,
            concept_id=req.concept_id,
            style_preset=req.style_preset,
            aspect_ratio=req.aspect_ratio,
            variant_key=req.variant_key,
            query_embedding=q_vec,
            semantic_threshold=req.semantic_threshold,
            allow_smart_crop=req.allow_smart_crop,
            base_dir=target_base,
        )
        if hit is not None:
            asset = hit["asset"]
            return {
                "status": "resolved",
                "resolution_source": hit["resolution_source"],
                "cost_vnd": 0,
                "asset": {
                    "asset_id": asset["asset_id"],
                    "concept_id": asset["concept_id"],
                    "ratio": asset["aspect_ratio"],
                    "paths": {
                        "png": str((target_base / asset["png_relpath"]).as_posix()) if asset.get("png_relpath") else None,
                        "webp": str((target_base / asset["webp_relpath"]).as_posix()) if asset.get("webp_relpath") else None,
                    },
                    "url_webp": f"/v1/assets/{asset['asset_id']}/file?format=webp&ratio={asset['aspect_ratio']}",
                },
            }

        fallback = search_assets(conn, style_preset=req.style_preset, limit=3)
        if req.policy == "cache_only":
            return JSONResponse(
                status_code=404,
                content={
                    "error_code": "ASSET_NOT_IN_CACHE",
                    "detail": "Asset not found in 0-VND cache.",
                    "fallback_candidates": fallback,
                },
            )

        budget = get_budget_status(conn)
        if budget["blocked"]:
            return JSONResponse(
                status_code=402,
                content={
                    "error_code": "BUDGET_GUARD_LOCKED",
                    "detail": "Monthly hard cap or manual lock active.",
                    "fallback_candidates": fallback,
                },
            )

        canonical = resolve_alias(conn, req.concept_id)
        exact = compute_exact_hash(canonical, req.style_preset, req.aspect_ratio, req.variant_key)
        idem = req.idempotency_key or f"batch:{exact}:batch_flash"
        existing = conn.execute(
            "SELECT queue_id FROM batch_queue WHERE idempotency_key = ? AND status IN ('queued','reserved','submitted','processing','postprocessing')",
            (idem,),
        ).fetchone()
        if existing is not None:
            return JSONResponse(
                status_code=409,
                content={
                    "error_code": "IN_FLIGHT_DUPLICATE",
                    "job_id": existing["queue_id"],
                    "fallback_candidates": fallback,
                },
            )

        qid = new_id("q")
        unit_cost = PRICE_VND_PER_IMAGE["batch_flash"]
        conn.execute("BEGIN IMMEDIATE")
        try:
            conn.execute(
                """
                INSERT INTO batch_queue (
                    queue_id, idempotency_key, concept_id, exact_hash, style_preset,
                    aspect_ratio, variant_key, prompt_payload_json, tier, bucket,
                    estimated_cost_vnd, requested_by
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'batch_flash', ?, ?, 'api_resolve')
                """,
                (
                    qid, idem, canonical, exact, req.style_preset,
                    req.aspect_ratio, req.variant_key,
                    json.dumps(req.model_dump(), ensure_ascii=False),
                    req.bucket, unit_cost,
                ),
            )
            conn.execute("COMMIT")
        except Exception:
            conn.execute("ROLLBACK")
            raise

        return JSONResponse(
            status_code=202,
            content={
                "status": "queued",
                "error_code": "QUEUED_FOR_BATCH",
                "queue_item_id": qid,
                "estimated_cost_vnd": unit_cost,
                "fallback_candidates": fallback,
            },
        )

    @app.post("/v1/assets/estimate", summary="Ước tính chi phí sinh ảnh Gemini cho danh sách mục, trả estimate_token dùng khi xếp hàng")
    def api_estimate(req: EstimateRequest, conn: sqlite3.Connection = Depends(get_conn)):
        items = [i.model_dump() for i in req.items]
        return estimate_generation_cost(
            conn,
            items,
            tier=req.tier,
            bucket=req.bucket,
            request_source=req.request_source,
            create_token=True,
            base_dir=target_base,
        )

    @app.get("/v1/batch/queue", summary="Xem hàng đợi sinh ảnh theo lô (lọc theo trạng thái)")
    def api_list_batch_queue(
        status: str | None = None,
        limit: int = 50,
        conn: sqlite3.Connection = Depends(get_conn),
    ):
        if status:
            rows = conn.execute(
                "SELECT * FROM batch_queue WHERE status = ? ORDER BY priority ASC, created_at ASC LIMIT ?",
                (status, limit),
            ).fetchall()
        else:
            rows = conn.execute(
                "SELECT * FROM batch_queue ORDER BY created_at DESC LIMIT ?",
                (limit,),
            ).fetchall()
        return {"count": len(rows), "items": [dict(r) for r in rows]}

    @app.post("/v1/batch/queue", summary="Xếp mục vào hàng đợi sinh ảnh theo lô (cần estimate_token, có kiểm ngân sách)")
    def api_enqueue_batch(req: BatchQueueRequest, conn: sqlite3.Connection = Depends(get_conn)):
        return enqueue_batch_items(
            conn,
            req.items,
            estimate_token=req.estimate_token,
            bucket=req.bucket,
            tier=req.tier,
            request_source=req.request_source,
            dry_run=req.dry_run,
            base_dir=target_base,
        )

    @app.post("/v1/batch/submit", summary="Gửi các mục đang chờ thành một Gemini Batch job (tốn tiền, có chặn ngân sách)")
    def api_submit_batch(req: BatchSubmitRequest, conn: sqlite3.Connection = Depends(get_conn)):
        return submit_batch_queue(
            conn,
            bucket=req.bucket,
            limit=req.limit,
            request_source=req.request_source,
            dry_run=req.dry_run,
        )

    @app.post("/v1/batch/collect", summary="Thu kết quả Gemini Batch job đã gửi, hậu xử lý và đăng ký ảnh đạt vào imeji.db (miễn phí)")
    def api_collect_batch(
        job_id: str | None = None,
        qc_status: Literal["pending", "approved"] = "pending",
        conn: sqlite3.Connection = Depends(get_conn),
    ):
        return collect_batch_jobs(conn, job_id=job_id, qc_status=qc_status, base_dir=target_base)

    @app.post("/v1/batch/{job_id}/sync", summary="Cập nhật trạng thái một Gemini Batch job (tùy chọn chờ đến khi xong)")
    def api_sync_batch_job(
        job_id: str,
        poll: bool = False,
        conn: sqlite3.Connection = Depends(get_conn),
    ):
        rows = conn.execute(
            "SELECT queue_id, status, resulting_asset_id, error_message FROM batch_queue WHERE provider_batch_job_id = ?",
            (job_id,),
        ).fetchall()
        if not rows:
            raise HTTPException(status_code=404, detail="Batch job not found.")
        if poll:
            collect_res = collect_batch_jobs(conn, job_id=job_id, base_dir=target_base)
            rows = conn.execute(
                "SELECT queue_id, status, resulting_asset_id, error_message FROM batch_queue WHERE provider_batch_job_id = ?",
                (job_id,),
            ).fetchall()
            return {"job_id": job_id, "collect": collect_res, "items": [dict(r) for r in rows]}
        return {"job_id": job_id, "items": [dict(r) for r in rows]}

    @app.post("/v1/assets/{asset_id}/review", summary="Duyệt QC một tài sản: đạt / loại kèm ghi chú")
    def api_review_asset(asset_id: str, req: ReviewRequest, conn: sqlite3.Connection = Depends(get_conn)):
        row = conn.execute("SELECT * FROM assets WHERE asset_id = ?", (asset_id,)).fetchone()
        if row is None:
            raise HTTPException(status_code=404, detail="Asset not found.")

        new_status = "approved" if req.action == "approve" else "rejected"
        report = json.dumps({"action": req.action, "reason": req.reason}, ensure_ascii=False)
        conn.execute("BEGIN IMMEDIATE")
        try:
            conn.execute(
                """
                UPDATE assets
                SET qc_status = ?, qc_report_json = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                WHERE asset_id = ?
                """,
                (new_status, report, asset_id),
            )
            conn.execute("COMMIT")
        except Exception:
            conn.execute("ROLLBACK")
            raise
        return {"asset_id": asset_id, "qc_status": new_status}

    @app.get("/v1/budget/status", summary="Chi tiêu sinh ảnh tháng này so với trần ngân sách và các hạn mức (miễn phí)")
    def api_budget_status(month: str | None = None, conn: sqlite3.Connection = Depends(get_conn)):
        return get_budget_status(conn, billing_month=month)

    @app.get("/v1/system/status", summary="Tình trạng imeji: số tài sản, embedding, hàng đợi, khóa GEMINI_API_KEY")
    def api_system_status(conn: sqlite3.Connection = Depends(get_conn)):
        q_rows = conn.execute("SELECT status, COUNT(*) AS cnt FROM batch_queue GROUP BY status").fetchall()
        a_rows = conn.execute("SELECT qc_status, COUNT(*) AS cnt FROM assets GROUP BY qc_status").fetchall()
        emb_cnt = conn.execute("SELECT COUNT(*) FROM semantic_embeddings").fetchone()[0]
        return {
            "status": "ok",
            "port": 8001,
            "gemini_key_loaded": bool(os.environ.get("GEMINI_API_KEY")),
            "embeddings_count": int(emb_cnt),
            "rembg_installed": importlib.util.find_spec("rembg") is not None,
            "default_bg_mode": "chroma_green",
            "queue_counts": {r["status"]: int(r["cnt"]) for r in q_rows},
            "asset_counts": {r["qc_status"]: int(r["cnt"]) for r in a_rows},
        }

    @app.delete("/v1/assets/{asset_id}", summary="Xóa một tài sản khỏi imeji.db (tùy chọn xóa cả file)")
    def api_delete_asset(
        asset_id: str,
        delete_files: bool = True,
        conn: sqlite3.Connection = Depends(get_conn),
    ):
        row = conn.execute("SELECT * FROM assets WHERE asset_id = ?", (asset_id,)).fetchone()
        if row is None:
            raise HTTPException(status_code=404, detail="Asset not found.")

        removed_files: list[str] = []
        if delete_files:
            base_resolved = target_base.resolve()
            for col in ("png_relpath", "webp_relpath", "media_relpath"):
                rel = row[col]
                if not rel:
                    continue
                candidate = (target_base / rel).resolve()
                if base_resolved in candidate.parents and candidate.is_file():
                    candidate.unlink()
                    removed_files.append(rel)

        conn.execute("BEGIN IMMEDIATE")
        try:
            conn.execute("DELETE FROM assets WHERE asset_id = ?", (asset_id,))
            conn.execute("COMMIT")
        except Exception:
            conn.execute("ROLLBACK")
            raise
        return {"deleted": True, "asset_id": asset_id, "files_removed": removed_files}

    @app.post("/v1/scenes/import", summary="Nhập ảnh cảnh/nền từ Google Flow vào kho tài sản")
    def api_import_flow_scene(req: FlowImportRequest, conn: sqlite3.Connection = Depends(get_conn)):
        if req.scan_inbox or not req.file_path:
            return scan_flow_inbox(conn, qc_status=req.qc_status, base_dir=target_base)
        try:
            return import_flow_asset(
                conn,
                file_path=req.file_path,
                category=req.category,
                concept_id=req.concept_id,
                tags=req.tags or None,
                qc_status=req.qc_status,
                base_dir=target_base,
            )
        except (FileNotFoundError, ValueError) as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc

    @app.post("/v1/export/{target}", summary="Xuất gói tài sản cho một đích (ví dụ opencut) theo tag")
    def api_export_bundle(
        target: Literal["anki", "opencut", "web"],
        tag: str | None = None,
        conn: sqlite3.Connection = Depends(get_conn),
    ):
        assets = search_assets(conn, tags=[tag] if tag else None, limit=500)
        export_dir = target_base / "raw" / "exports"
        export_dir.mkdir(parents=True, exist_ok=True)
        manifest_path = export_dir / f"{target}_manifest.json"
        manifest_path.write_text(json.dumps({"target": target, "count": len(assets), "assets": assets}, indent=2, ensure_ascii=False), encoding="utf-8")

        if target == "anki":
            zip_path = export_dir / "anki_media.zip"
            with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
                base_resolved = target_base.resolve()
                for a in assets:
                    rel = a.get("webp_relpath") or a.get("png_relpath")
                    if rel:
                        candidate = (base_resolved / str(rel)).resolve()
                        if base_resolved in candidate.parents and candidate.is_file():
                            zf.write(candidate, arcname=candidate.name)
            return {"target": target, "count": len(assets), "bundle_path": str(zip_path), "manifest_path": str(manifest_path)}

        return {"target": target, "count": len(assets), "manifest_path": str(manifest_path)}

    @app.get("/v1/sd/status", summary="Trạng thái Stable Diffusion WebUI local")
    def api_sd_status():
        return sd_status(base_dir=target_base)

    @app.post("/v1/sd/start", summary="Bật Stable Diffusion WebUI local (chờ tới khi sẵn sàng)")
    def api_sd_start(timeout_s: int = 180):
        try:
            return start_sd_webui(timeout_s=timeout_s, base_dir=target_base)
        except GeneratorError as exc:
            raise HTTPException(status_code=exc.status_code, detail={"error_code": exc.error_code, "message": str(exc)}) from exc

    @app.post("/v1/sd/stop", summary="Tắt Stable Diffusion WebUI local")
    def api_sd_stop():
        return stop_sd_webui(base_dir=target_base)

    @app.post("/v1/sd/generate", summary="Sinh ảnh bằng Stable Diffusion local cho một concept (miễn phí, chạy trên GPU máy)")
    def api_sd_generate(req: SDGenerateRequest, conn: sqlite3.Connection = Depends(get_conn)):
        try:
            return generate_sd_image(
                conn,
                req.model_dump(),
                auto_start=req.auto_start,
                auto_stop=req.auto_stop,
                hires_scale=req.hires_scale,
                qc_status=req.qc_status,
                base_dir=target_base,
            )
        except GeneratorError as exc:
            raise HTTPException(status_code=exc.status_code, detail={"error_code": exc.error_code, "message": str(exc)}) from exc

    return app


app = create_app()

if __name__ == "__main__":
    import uvicorn

    uvicorn.run("imeji.server:app", host="127.0.0.1", port=8001, reload=False)
