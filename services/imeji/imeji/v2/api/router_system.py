"""REST router for /jobs/* and /system/* endpoints."""

from __future__ import annotations

from fastapi import APIRouter, HTTPException, Request

from ..core.engine import CoreEngine
from .schemas import GCRequest

router = APIRouter(tags=["system"])


def _engine(request: Request) -> CoreEngine:
    return request.app.state.engine


@router.get("/jobs/{job_id}", summary="Trạng thái một job sinh ảnh/âm thanh (queued, running, done, failed) và kết quả")
def get_job_status(job_id: str, request: Request):
    engine = _engine(request)
    job = engine.scheduler.get_job(job_id)
    if job is None:
        raise HTTPException(status_code=404, detail=f"Job '{job_id}' not found.")
    return {
        "job_id": job["job_id"],
        "batch_id": job["batch_id"],
        "media_kind": job["media_kind"],
        "provider": job["provider"],
        "status": job["status"],
        "asset_id": job["asset_id"],
        "retry_count": int(job["retry_count"]),
        "latency_ms": int(job["latency_ms"] or 0),
        "error_message": job["error_message"],
        "created_at": job["created_at"],
        "updated_at": job["updated_at"],
    }


@router.get("/jobs/batch/{batch_id}", summary="Trạng thái một lô sinh ảnh")
def get_batch_status(batch_id: str, request: Request):
    engine = _engine(request)
    batch = engine.scheduler.get_batch_status(batch_id)
    if batch is None:
        raise HTTPException(status_code=404, detail=f"Batch '{batch_id}' not found.")
    return batch


@router.get("/system/health", summary="Sức khỏe IMEJI v2: GPU đang dùng, hồ sơ phần cứng, độ dài hàng đợi, preset âm thanh")
def system_health(request: Request):
    engine = _engine(request)
    return {
        "status": "ok",
        "hardware_profile": engine.settings.hardware.profile,
        "active_gpu_provider": engine.vram.active_provider_name,
        "queue_depth": engine.scheduler.queue_depth,
        "queue_max": engine.scheduler.max_queue_size,
        "idle_unload_ttl_sec": engine.vram.idle_ttl_sec,
        "image_presets": engine.presets.list_image_presets(),
        "audio_presets": engine.presets.list_audio_presets(),
        "providers": engine.registry.list_all(),
    }


@router.post("/system/unload", summary="Nhả model khỏi VRAM (giải phóng GPU cho việc khác, ví dụ render)")
def system_unload(request: Request):
    engine = _engine(request)
    unloaded = engine.vram.unload_active()
    return {
        "unloaded_provider": unloaded,
        "active_gpu_provider": engine.vram.active_provider_name,
        "status": "idle",
    }


@router.post("/system/gc", summary="Dọn file tạm và asset hết hạn của IMEJI v2")
def system_gc(req: GCRequest, request: Request):
    engine = _engine(request)
    max_mb = engine.settings.storage.cache_max_mb if req.max_cache_mb is None else req.max_cache_mb
    miopen_dir = engine.settings.resolve_path(engine.settings.hardware.miopen_cache_dir)
    return engine.store.run_gc(
        max_cache_mb=max_mb,
        delete_orphans=req.delete_orphans,
        dry_run=req.dry_run,
        exclude_dirs=(miopen_dir,),
    )
