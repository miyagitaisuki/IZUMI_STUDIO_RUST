"""0-VND manager for Google Flow intro, outro, and background assets (video + image)."""

from __future__ import annotations

import json
import math
import re
import shutil
import sqlite3
import subprocess
import zipfile
from pathlib import Path
from typing import Any, Literal

from PIL import Image

from .cache import compute_exact_hash, register_asset
from .config import BASE_DIR
from .embeddings import index_asset_embedding
from .postprocess import compute_phash, export_png_webp

SCENE_CATEGORIES = ("intro", "outro", "background")
IMAGE_EXTS = {".png", ".jpg", ".jpeg", ".webp"}
VIDEO_EXTS = {".mp4", ".webm", ".mov"}


def _safe_slug(text: str) -> str:
    return re.sub(r"[^\w.-]+", "_", text.strip().lower()).strip("_") or "scene"


def infer_aspect_ratio(width: int, height: int) -> str:
    if width <= 0 or height <= 0:
        return "16:9"
    ratio = width / height
    candidates = {
        "16:9": 16 / 9,
        "9:16": 9 / 16,
        "4:3": 4 / 3,
        "3:4": 3 / 4,
        "1:1": 1.0,
    }
    best = min(candidates.items(), key=lambda kv: abs(kv[1] - ratio))
    if abs(best[1] - ratio) < 0.08:
        return best[0]
    g = math.gcd(width, height)
    return f"{width // g}:{height // g}"


def _probe_video(video_path: Path) -> dict[str, int]:
    """Use ffprobe to read video width, height, and duration_ms."""
    cmd = [
        "ffprobe",
        "-v",
        "error",
        "-select_streams",
        "v:0",
        "-show_entries",
        "stream=width,height:format=duration",
        "-of",
        "json",
        str(video_path),
    ]
    res = subprocess.run(cmd, capture_output=True, text=True, timeout=30, check=True)
    data = json.loads(res.stdout or "{}")
    stream = (data.get("streams") or [{}])[0]
    fmt = data.get("format") or {}
    w = int(stream.get("width") or 1920)
    h = int(stream.get("height") or 1080)
    dur_s = float(fmt.get("duration") or 0.0)
    return {"width": w, "height": h, "duration_ms": int(round(dur_s * 1000))}


def _extract_video_thumbnail(video_path: Path, out_webp: Path, *, seek_sec: float = 0.5) -> None:
    """Extract a representative WebP frame from a Google Flow video using ffmpeg."""
    out_webp.parent.mkdir(parents=True, exist_ok=True)
    cmd = [
        "ffmpeg",
        "-y",
        "-ss",
        str(seek_sec),
        "-i",
        str(video_path),
        "-frames:v",
        "1",
        "-vf",
        "scale='min(960,iw)':-2",
        str(out_webp),
    ]
    res = subprocess.run(cmd, capture_output=True, text=True, timeout=60)
    if res.returncode != 0 or not out_webp.exists():
        # Retry at 0.0s for very short clips
        cmd[3] = "0"
        subprocess.run(cmd, capture_output=True, text=True, timeout=60, check=True)


def import_flow_asset(
    conn: sqlite3.Connection,
    *,
    file_path: Path | str,
    category: Literal["intro", "outro", "background"],
    concept_id: str | None = None,
    aspect_ratio: str | None = None,
    variant_key: str = "default",
    tags: list[str] | None = None,
    prompt_used: str | None = None,
    qc_status: str = "approved",
    base_dir: Path = BASE_DIR,
) -> dict[str, Any]:
    """Import a Google Flow video or image into assets/scenes/<category>/ and register in imeji.db (0 VND)."""
    if category not in SCENE_CATEGORIES:
        raise ValueError(f"Unsupported scene category: {category}. Expected one of {SCENE_CATEGORIES}")

    src = Path(file_path)
    if not src.is_file():
        raise FileNotFoundError(f"Source file not found: {src}")

    ext = src.suffix.lower()
    if ext not in IMAGE_EXTS and ext not in VIDEO_EXTS:
        raise ValueError(f"Unsupported file extension '{ext}'. Supported: {sorted(IMAGE_EXTS | VIDEO_EXTS)}")

    slug = _safe_slug(src.stem)
    canon_concept = concept_id or f"{category}:{slug}"
    out_dir = base_dir / "assets" / "scenes" / category
    out_dir.mkdir(parents=True, exist_ok=True)
    merged_tags = list(dict.fromkeys([*(tags or []), category, "google_flow", slug]))

    png_rel: str | None = None
    webp_rel: str | None = None
    media_rel: str | None = None
    png_bytes = 0
    webp_bytes = 0
    duration_ms = 0
    mime_type: str

    if ext in IMAGE_EXTS:
        with Image.open(src) as im:
            rgba = im.convert("RGBA")
            w, h = rgba.size
            phash = compute_phash(rgba)
            exported = export_png_webp(rgba, out_dir, slug)
        png_rel = exported["png_path"].relative_to(base_dir).as_posix()
        webp_rel = exported["webp_path"].relative_to(base_dir).as_posix()
        png_bytes = exported["png_bytes"]
        webp_bytes = exported["webp_bytes"]
        mime_type = "image/webp"
    else:
        meta = _probe_video(src)
        w, h, duration_ms = meta["width"], meta["height"], meta["duration_ms"]
        dst_video = out_dir / f"{slug}{ext}"
        if src.resolve() != dst_video.resolve():
            shutil.copy2(src, dst_video)
        thumb_webp = out_dir / f"{slug}_thumb.webp"
        _extract_video_thumbnail(dst_video, thumb_webp)
        with Image.open(thumb_webp) as th:
            phash = compute_phash(th)
        media_rel = dst_video.relative_to(base_dir).as_posix()
        webp_rel = thumb_webp.relative_to(base_dir).as_posix()
        webp_bytes = thumb_webp.stat().st_size
        mime_type = f"video/{ext.lstrip('.')}"

    final_ratio = aspect_ratio or infer_aspect_ratio(w, h)
    style_preset = f"flow_{category}"
    exact = compute_exact_hash(canon_concept, style_preset, final_ratio, variant_key)
    existing = conn.execute("SELECT asset_id FROM assets WHERE exact_hash = ?", (exact,)).fetchone()
    if existing is not None:
        return {
            "status": "skipped_existing",
            "asset_id": str(existing["asset_id"]),
            "concept_id": canon_concept,
            "category": category,
            "media_relpath": media_rel or webp_rel,
        }

    asset_id = register_asset(
        conn,
        concept_id=canon_concept,
        asset_type=category,
        style_preset=style_preset,
        aspect_ratio=final_ratio,
        variant_key=variant_key,
        derivation_method="google_flow",
        prompt_used=prompt_used,
        png_relpath=png_rel,
        webp_relpath=webp_rel,
        media_relpath=media_rel,
        mime_type=mime_type,
        duration_ms=duration_ms,
        width=w,
        height=h,
        png_bytes=png_bytes,
        webp_bytes=webp_bytes,
        phash=phash,
        qc_status=qc_status,
        tags=merged_tags,
    )
    index_asset_embedding(
        conn,
        asset_id=asset_id,
        concept_id=canon_concept,
        style_preset=style_preset,
        source_text=" ".join(filter(None, [canon_concept, category, prompt_used or "", " ".join(merged_tags)])),
    )

    return {
        "status": "imported",
        "asset_id": asset_id,
        "concept_id": canon_concept,
        "category": category,
        "aspect_ratio": final_ratio,
        "width": w,
        "height": h,
        "duration_ms": duration_ms,
        "mime_type": mime_type,
        "webp_relpath": webp_rel,
        "media_relpath": media_rel,
    }


def scan_flow_inbox(
    conn: sqlite3.Connection,
    *,
    inbox_dir: Path | None = None,
    qc_status: str = "approved",
    base_dir: Path = BASE_DIR,
) -> dict[str, Any]:
    """Scan raw/google_flow/{intro,outro,background}/ and import all supported media at 0 VND."""
    root = inbox_dir or (base_dir / "raw" / "google_flow")
    imported: list[dict[str, Any]] = []
    skipped = 0
    errors: list[dict[str, str]] = []

    for cat in SCENE_CATEGORIES:
        cat_dir = root / cat
        cat_dir.mkdir(parents=True, exist_ok=True)
        # Auto-extract any .zip archives downloaded from Google Flow (including subfolders)
        for zpath in sorted(cat_dir.rglob("*.zip")):
            with zipfile.ZipFile(zpath, "r") as zf:
                for member in zf.infolist():
                    if member.is_dir():
                        continue
                    fname = Path(member.filename).name
                    if not fname or Path(fname).suffix.lower() not in (IMAGE_EXTS | VIDEO_EXTS):
                        continue
                    target = zpath.parent / fname
                    if not target.exists():
                        target.write_bytes(zf.read(member.filename))
        for f in sorted(cat_dir.rglob("*")):
            if not f.is_file() or f.suffix.lower() not in (IMAGE_EXTS | VIDEO_EXTS):
                continue
            rel_parts = [p.lower() for p in f.parent.relative_to(cat_dir).parts if p]
            try:
                res = import_flow_asset(
                    conn,
                    file_path=f,
                    category=cat,  # type: ignore[arg-type]
                    tags=rel_parts or None,
                    qc_status=qc_status,
                    base_dir=base_dir,
                )
                if res["status"] == "skipped_existing":
                    skipped += 1
                else:
                    imported.append(res)
            except Exception as exc:
                errors.append({"file": str(f), "error": str(exc)})

    return {
        "inbox_dir": str(root),
        "imported_count": len(imported),
        "skipped_existing": skipped,
        "errors": errors,
        "items": imported,
    }
