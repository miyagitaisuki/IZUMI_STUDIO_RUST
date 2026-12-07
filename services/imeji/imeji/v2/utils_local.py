"""Pure local utilities for IMEJI v2 (zero dependency on v1 imeji.config or .env)."""

from __future__ import annotations

import hashlib
import re

import numpy as np
from PIL import Image

from ..alpha_clean import clean_sprite_alpha

LOCAL_EMBEDDING_MODEL = "local:char_ngram_256"
EMBEDDING_DIMS = 256


def compute_char_ngram_embedding(text: str, *, dims: int = EMBEDDING_DIMS) -> tuple[np.ndarray, str]:
    """Deterministic L2-normalized 256-dim character+token n-gram embedding (0 MB model RAM)."""
    norm_text = " ".join(text.strip().lower().split())
    vec = np.zeros(dims, dtype="<f4")
    if not norm_text:
        vec[0] = 1.0
        return vec, LOCAL_EMBEDDING_MODEL

    tokens = re.findall(r"[a-z0-9\u3040-\u30ff\u4e00-\u9fff]+", norm_text)
    features: list[tuple[str, float]] = []
    for tok in tokens:
        features.append((f"w:{tok}", 2.0))
        padded = f"^{tok}$"
        for i in range(max(1, len(padded) - 2)):
            features.append((f"c3:{padded[i:i+3]}", 1.0))

    if not features:
        features.append((f"raw:{norm_text}", 1.0))

    for feat, weight in features:
        digest = hashlib.blake2b(feat.encode("utf-8"), digest_size=8).digest()
        h = int.from_bytes(digest, "little")
        idx = h % dims
        sign = 1.0 if ((h >> 8) & 1) == 0 else -1.0
        vec[idx] += sign * weight

    norm = float(np.linalg.norm(vec))
    if norm > 0.0:
        vec /= norm
    else:
        vec[0] = 1.0
    return vec, LOCAL_EMBEDDING_MODEL


def _zero_transparent_rgb(img: Image.Image) -> Image.Image:
    """Zero RGB on fully transparent pixels so palette quantization never wastes slots on chroma green."""
    arr = np.asarray(img.convert("RGBA"), dtype=np.uint8).copy()
    arr[arr[:, :, 3] == 0, :3] = 0
    return Image.fromarray(arr, mode="RGBA")


def remove_bg_chroma_green(
    img: Image.Image,
    *,
    green_dominance: int = 35,
    min_green: int = 90,
    despill: bool = True,
    clean_edges: bool = True,
) -> Image.Image:
    """Remove pure chroma-green background with soft alpha feathering, green despill, and edge/speck cleanup."""
    rgba = img.convert("RGBA")
    arr = np.asarray(rgba, dtype=np.int16)
    h, w = arr.shape[:2]
    if h == 0 or w == 0:
        return rgba
    r, g, b, a = arr[:, :, 0], arr[:, :, 1], arr[:, :, 2], arr[:, :, 3]

    max_rb = np.maximum(r, b)
    green_excess = g - max_rb

    bg_mask = ((g >= min_green) & (green_excess >= green_dominance)) | (
        (g >= 140) & (green_excess >= 12)
    )
    soft_mask = (g >= min_green - 20) & (green_excess >= green_dominance // 2) & (~bg_mask)

    out = arr.copy()
    out[bg_mask, 3] = 0

    if np.any(soft_mask):
        factor = np.clip(
            1.0 - (green_excess[soft_mask] - green_dominance // 2) / max(1, green_dominance // 2),
            0.0,
            1.0,
        )
        out[soft_mask, 3] = np.clip(a[soft_mask] * factor, 0, 255).astype(np.int16)

    if despill:
        fringe = (green_excess > 0) & (out[:, :, 3] > 0)
        out[fringe, 1] = max_rb[fringe]

    # Fallback: if the model ignored chroma green and painted a uniform solid background,
    # flood-fill from image borders to remove only the connected exterior background.
    h, w = out.shape[:2]
    border_alpha = np.concatenate([out[0, :, 3], out[-1, :, 3], out[:, 0, 3], out[:, -1, 3]])
    if float(np.mean(border_alpha > 128)) > 0.75:
        from collections import deque

        corners = np.array([out[0, 0, :3], out[0, w - 1, :3], out[h - 1, 0, :3], out[h - 1, w - 1, :3]], dtype=np.float32)
        bg_rgb = np.median(corners, axis=0)
        rgb = out[:, :, :3].astype(np.float32)
        dist = np.linalg.norm(rgb - bg_rgb, axis=2)
        tol = 36.0
        visited = np.zeros((h, w), dtype=bool)
        q: deque[tuple[int, int]] = deque()
        for x in range(w):
            for y in (0, h - 1):
                if dist[y, x] <= tol and out[y, x, 3] > 0:
                    visited[y, x] = True
                    q.append((y, x))
        for y in range(h):
            for x in (0, w - 1):
                if not visited[y, x] and dist[y, x] <= tol and out[y, x, 3] > 0:
                    visited[y, x] = True
                    q.append((y, x))
        while q:
            cy, cx = q.popleft()
            out[cy, cx, 3] = 0
            for dy, dx in ((-1, 0), (1, 0), (0, -1), (0, 1)):
                ny, nx = cy + dy, cx + dx
                if 0 <= ny < h and 0 <= nx < w and not visited[ny, nx] and dist[ny, nx] <= tol and out[ny, nx, 3] > 0:
                    visited[ny, nx] = True
                    q.append((ny, nx))

    cleaned = Image.fromarray(np.clip(out, 0, 255).astype(np.uint8), mode="RGBA")
    if clean_edges:
        cleaned = clean_sprite_alpha(cleaned, trim_halo_px=1, despill_green=despill)
    return _zero_transparent_rgb(cleaned)


def remove_background_v2(img: Image.Image, mode: str = "chroma_green", *, clean_edges: bool = True) -> Image.Image:
    if mode == "chroma_green":
        return remove_bg_chroma_green(img, clean_edges=clean_edges)
    if mode == "rembg":
        try:
            from rembg import remove  # type: ignore
        except ImportError as exc:
            raise RuntimeError("rembg is not installed. Install with `pip install rembg` or use bg_mode='chroma_green'.") from exc
        cleaned = remove(img.convert("RGBA")).convert("RGBA")
        if clean_edges:
            cleaned = clean_sprite_alpha(cleaned, trim_halo_px=1, despill_green=False)
        return _zero_transparent_rgb(cleaned)
    if mode == "none":
        return img.convert("RGBA")
    raise ValueError(f"Unsupported background removal mode: '{mode}'")
