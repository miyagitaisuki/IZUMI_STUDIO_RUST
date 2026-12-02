"""REST router for /audio/* endpoints (SFX + 10-20s seamless BGM loops)."""

from __future__ import annotations

import json

from fastapi import APIRouter, HTTPException, Query, Request
from fastapi.responses import FileResponse, JSONResponse

from ..core.engine import CoreEngine
from .schemas import AudioMusicRequest, AudioSFXRequest

router = APIRouter(prefix="/audio", tags=["audio"])


def _engine(request: Request) -> CoreEngine:
    return request.app.state.engine


@router.get("", summary="Liệt kê thư viện âm thanh IMEJI v2 (SFX, nhạc nền) theo từ khóa, loại, tag, có lặp được")
def list_audio(
    request: Request,
    query: str | None = Query(default=None),
    kind: str | None = Query(default=None, description="Filter by 'sfx', 'music', or 'all'"),
    tag: str | None = Query(default=None),
    loopable: bool | None = Query(default=None),
    limit: int = Query(default=50, ge=1, le=200),
    offset: int = Query(default=0, ge=0),
):
    engine = _engine(request)
    items = engine.store.list_assets(
        media_kind="audio",
        asset_kind=kind,
        query=query,
        tag=tag,
        loopable=loopable,
        limit=limit,
        offset=offset,
    )
    return {"count": len(items), "assets": items}


@router.post("/sfx", summary="Sinh hoặc lấy lại từ cache một hiệu ứng âm thanh (SFX) từ mô tả; trả asset và đường dẫn file")
def generate_sfx(req: AudioSFXRequest, request: Request):
    engine = _engine(request)
    res = engine.submit_audio(req.model_dump(), task="sfx")
    status_code = 200 if res.get("status") == "completed" else 202
    return JSONResponse(status_code=status_code, content=res)


@router.post("/music", summary="[Không dùng cho BGM chính thức] Chỉ giữ tương thích nội bộ; BGM dùng Google Lyria, AI audio chỉ tạo SFX")
def generate_music(req: AudioMusicRequest, request: Request):
    engine = _engine(request)
    res = engine.submit_audio(req.model_dump(), task="music")
    status_code = 200 if res.get("status") == "completed" else 202
    return JSONResponse(status_code=status_code, content=res)


@router.get("/{asset_id}", summary="Lấy file âm thanh (hoặc metadata, dạng sóng) của một asset")
def get_audio(
    asset_id: str,
    request: Request,
    meta: bool = Query(default=False),
    waveform: bool = Query(default=False),
):
    engine = _engine(request)
    asset = engine.store.get_asset(asset_id, media_kind="audio", bump_usage=not meta)
    if asset is None:
        raise HTTPException(status_code=404, detail=f"Audio asset '{asset_id}' not found.")

    if meta:
        out = dict(asset)
        out["loopable"] = bool(out.get("loopable"))
        if isinstance(out.get("meta_json"), str):
            out["meta"] = json.loads(out.pop("meta_json"))
        return out

    rel = asset.get("thumb_relpath") if waveform else asset.get("file_relpath")
    if not rel:
        raise HTTPException(status_code=404, detail="Requested audio file variant is unavailable.")
    path = engine.store.resolve_safe(str(rel))
    if not path.is_file():
        raise HTTPException(status_code=404, detail=f"File missing on disk: {rel}")

    media_type = "image/png" if waveform else str(asset["mime_type"])
    return FileResponse(path, media_type=media_type)


@router.delete("/{asset_id}", summary="Xóa một asset âm thanh khỏi thư viện IMEJI v2")
def delete_audio(asset_id: str, request: Request):
    engine = _engine(request)
    deleted = engine.store.delete_asset(asset_id, media_kind="audio")
    if deleted is None:
        raise HTTPException(status_code=404, detail=f"Audio asset '{asset_id}' not found.")
    return deleted
