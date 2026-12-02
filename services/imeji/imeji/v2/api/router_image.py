"""REST router for /image/* endpoints."""

from __future__ import annotations

import json
from typing import Any

from fastapi import APIRouter, HTTPException, Query, Request
from fastapi.responses import FileResponse, JSONResponse

from ..core.engine import CoreEngine
from .schemas import ImageBatchRequest, ImageGenerateRequest

router = APIRouter(prefix="/image", tags=["image"])


def _engine(request: Request) -> CoreEngine:
    return request.app.state.engine


@router.post("/generate", summary="Sinh một ảnh local (SD) từ prompt, tùy chọn nền trong suốt; trả job hoặc asset")
def generate_image(req: ImageGenerateRequest, request: Request):
    engine = _engine(request)
    res = engine.submit_image(req.model_dump())
    status_code = 200 if res.get("status") == "completed" else 202
    return JSONResponse(status_code=status_code, content=res)


@router.post("/batch", status_code=202, summary="Xếp nhiều ảnh cần sinh thành một lô (chạy nền), trả batch_id")
def generate_image_batch(req: ImageBatchRequest, request: Request):
    engine = _engine(request)
    payload: dict[str, Any] = {
        "provider": req.provider,
        "model": req.model,
        "defaults": req.defaults.model_dump(exclude_none=True),
        "items": [item.model_dump(exclude_none=True) for item in req.items],
    }
    res = engine.submit_image_batch(payload)
    return JSONResponse(status_code=202, content=res)


@router.get("/{asset_id}", summary="Lấy file ảnh (hoặc metadata, ảnh thu nhỏ) của một asset")
def get_image(
    asset_id: str,
    request: Request,
    meta: bool = Query(default=False),
    thumb: bool = Query(default=False),
):
    engine = _engine(request)
    asset = engine.store.get_asset(asset_id, media_kind="image", bump_usage=not meta)
    if asset is None:
        raise HTTPException(status_code=404, detail=f"Image asset '{asset_id}' not found.")

    if meta:
        out = dict(asset)
        if isinstance(out.get("meta_json"), str):
            out["meta"] = json.loads(out.pop("meta_json"))
        return out

    rel = asset.get("thumb_relpath") if thumb else asset.get("file_relpath")
    if not rel:
        raise HTTPException(status_code=404, detail="Requested image file variant is unavailable.")
    path = engine.store.resolve_safe(str(rel))
    if not path.is_file():
        raise HTTPException(status_code=404, detail=f"File missing on disk: {rel}")

    media_type = "image/webp" if (thumb or path.suffix.lower() == ".webp") else str(asset["mime_type"])
    return FileResponse(path, media_type=media_type)


@router.delete("/{asset_id}", summary="Xóa một asset ảnh khỏi thư viện IMEJI v2")
def delete_image(asset_id: str, request: Request):
    engine = _engine(request)
    deleted = engine.store.delete_asset(asset_id, media_kind="image")
    if deleted is None:
        raise HTTPException(status_code=404, detail=f"Image asset '{asset_id}' not found.")
    return deleted
