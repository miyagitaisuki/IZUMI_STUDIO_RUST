"""Pure Pillow/NumPy alpha cleanup & sprite artifact metrics (shared by IMEJI v1 and v2, zero dependency on imeji.config)."""

from __future__ import annotations

from typing import Any

import numpy as np
from PIL import Image


def _label_connected_components(mask: np.ndarray) -> tuple[np.ndarray, int]:
    """Label 8-connected components in a 2D boolean mask (uses scipy if available, else pure-Python fallback)."""
    try:
        from scipy import ndimage  # type: ignore

        structure = np.ones((3, 3), dtype=np.int32)
        labeled, count = ndimage.label(mask, structure=structure)
        return labeled, int(count)
    except ImportError:
        pass

    h, w = mask.shape
    labeled = np.zeros((h, w), dtype=np.int32)
    ys, xs = np.nonzero(mask)
    if ys.size == 0:
        return labeled, 0

    comp_id = 0
    for start_y, start_x in zip(ys.tolist(), xs.tolist()):
        if labeled[start_y, start_x] != 0:
            continue
        comp_id += 1
        stack = [(start_y, start_x)]
        labeled[start_y, start_x] = comp_id
        while stack:
            cy, cx = stack.pop()
            y0 = 0 if cy == 0 else cy - 1
            y1 = h if cy + 2 > h else cy + 2
            x0 = 0 if cx == 0 else cx - 1
            x1 = w if cx + 2 > w else cx + 2
            for ny in range(y0, y1):
                for nx in range(x0, x1):
                    if mask[ny, nx] and labeled[ny, nx] == 0:
                        labeled[ny, nx] = comp_id
                        stack.append((ny, nx))
    return labeled, comp_id


def _speck_cutoff(max_area: int, min_island_pixels: int, min_island_ratio: float, max_cutoff_pixels: int) -> int:
    raw = max(min_island_pixels, int(round(max_area * min_island_ratio)))
    return min(raw, max(min_island_pixels, max_cutoff_pixels))


def despeckle_alpha(
    img: Image.Image,
    *,
    alpha_threshold: int = 10,
    min_island_pixels: int = 64,
    min_island_ratio: float = 0.002,
    max_cutoff_pixels: int = 512,
) -> Image.Image:
    """Remove disconnected small alpha specks/islands (and their 1px ghost ring) while preserving main subject and props."""
    rgba = img.convert("RGBA")
    arr = np.asarray(rgba, dtype=np.uint8).copy()
    mask = arr[:, :, 3] > alpha_threshold
    if not np.any(mask):
        return Image.fromarray(arr, mode="RGBA")

    labeled, count = _label_connected_components(mask)
    if count <= 1:
        return Image.fromarray(arr, mode="RGBA")

    counts = np.bincount(labeled.ravel())
    counts[0] = 0
    max_area = int(counts.max())
    cutoff = _speck_cutoff(max_area, min_island_pixels, min_island_ratio, max_cutoff_pixels)

    keep_mask = counts >= cutoff
    keep_mask[int(counts.argmax())] = True
    keep_mask[0] = False

    drop_pixels = (labeled > 0) & (~keep_mask[labeled])
    if np.any(drop_pixels):
        padded = np.pad(drop_pixels, 1, mode="constant", constant_values=False)
        dilated = (
            drop_pixels
            | padded[:-2, 1:-1]
            | padded[2:, 1:-1]
            | padded[1:-1, :-2]
            | padded[1:-1, 2:]
            | padded[:-2, :-2]
            | padded[:-2, 2:]
            | padded[2:, :-2]
            | padded[2:, 2:]
        )
        ghost_ring = dilated & (arr[:, :, 3] > 0) & (arr[:, :, 3] <= alpha_threshold)
        arr[drop_pixels | ghost_ring, 3] = 0
    return Image.fromarray(arr, mode="RGBA")


def _neighbor_solid_rgb(arr: np.ndarray, solid: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Compute count and mean RGB of 8-connected solid (alpha >= 245) neighbors for every pixel."""
    h, w = arr.shape[:2]
    solid_f = solid.astype(np.float32)
    rgb_solid = arr[:, :, :3].astype(np.float32) * solid_f[:, :, None]
    pad_w = np.pad(solid_f, 1, mode="constant", constant_values=0.0)
    pad_rgb = np.pad(rgb_solid, ((1, 1), (1, 1), (0, 0)), mode="constant", constant_values=0.0)

    sum_w = np.zeros((h, w), dtype=np.float32)
    sum_rgb = np.zeros((h, w, 3), dtype=np.float32)
    for dy in (-1, 0, 1):
        for dx in (-1, 0, 1):
            if dy == 0 and dx == 0:
                continue
            ys = slice(1 + dy, 1 + dy + h)
            xs = slice(1 + dx, 1 + dx + w)
            sum_w += pad_w[ys, xs]
            sum_rgb += pad_rgb[ys, xs, :]

    mean_rgb = np.zeros((h, w, 3), dtype=np.float32)
    valid = sum_w > 0.0
    if np.any(valid):
        mean_rgb[valid] = sum_rgb[valid] / sum_w[valid, None]
    return sum_w, mean_rgb


def decontaminate_edges(
    img: Image.Image,
    *,
    trim_halo_px: int = 1,
    white_thresh: int = 220,
    low_alpha_cut: int = 24,
    despill_green: bool = True,
) -> Image.Image:
    """Trim bright/pale-green edge halos, cut faint border dust, and decontaminate semi-transparent edge RGB.

    Protects legitimate white clothing/hair anti-aliased edges by checking whether adjacent solid
    interior pixels are darker than the white halo threshold.
    """
    rgba = img.convert("RGBA")
    arr = np.asarray(rgba, dtype=np.int16).copy()
    h, w = arr.shape[:2]
    if h == 0 or w == 0:
        return rgba

    arr[(arr[:, :, 3] > 0) & (arr[:, :, 3] <= 8), 3] = 0

    interior_dark_ceiling = float(max(0, white_thresh - 35))
    for _ in range(max(0, int(trim_halo_px))):
        a = arr[:, :, 3]
        transparent = a == 0
        if np.all(transparent) or not np.any(transparent):
            break
        padded_t = np.pad(transparent, 1, mode="constant", constant_values=True)
        adj_trans = (
            padded_t[:-2, 1:-1]
            | padded_t[2:, 1:-1]
            | padded_t[1:-1, :-2]
            | padded_t[1:-1, 2:]
        )
        border = (~transparent) & adj_trans
        r, g, b = arr[:, :, 0], arr[:, :, 1], arr[:, :, 2]
        max_rb = np.maximum(r, b)
        green_excess = g - max_rb

        solid = a >= 245
        sum_w, mean_rgb = _neighbor_solid_rgb(arr, solid)
        neighbor_is_white = (sum_w > 0.0) & np.all(mean_rgb >= interior_dark_ceiling, axis=2)

        is_faint = border & (a <= low_alpha_cut)
        is_white_halo = (
            border
            & (a < 245)
            & (r >= white_thresh)
            & (g >= white_thresh)
            & (b >= white_thresh)
            & (~neighbor_is_white)
        )
        kill_mask = is_faint | is_white_halo
        if despill_green:
            is_green_halo = border & (a < 245) & (green_excess >= 12) & (g >= 110)
            kill_mask = kill_mask | is_green_halo

        if not np.any(kill_mask):
            break
        arr[kill_mask, 3] = 0

    a = arr[:, :, 3]
    r, g, b = arr[:, :, 0], arr[:, :, 1], arr[:, :, 2]
    solid = a >= 245
    semi_bright = (
        (a > 0)
        & (a < 245)
        & (r >= white_thresh)
        & (g >= white_thresh)
        & (b >= white_thresh)
    )
    if np.any(semi_bright) and np.any(solid):
        sum_w, mean_rgb = _neighbor_solid_rgb(arr, solid)
        neighbor_is_white = (sum_w > 0.0) & np.all(mean_rgb >= interior_dark_ceiling, axis=2)
        fixable = semi_bright & (sum_w > 0.0) & (~neighbor_is_white)
        if np.any(fixable):
            arr[fixable, :3] = np.round(mean_rgb[fixable]).astype(np.int16)

    if despill_green:
        r, g, b, a = arr[:, :, 0], arr[:, :, 1], arr[:, :, 2], arr[:, :, 3]
        max_rb = np.maximum(r, b)
        fringe = (a > 0) & (a < 245) & ((g - max_rb) > 0)
        arr[fringe, 1] = max_rb[fringe]

    return Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8), mode="RGBA")


def clean_sprite_alpha(img: Image.Image, *, trim_halo_px: int = 1, despill_green: bool = True) -> Image.Image:
    """Run full despeckle -> decontaminate_edges -> despeckle cleanup pipeline."""
    cleaned = despeckle_alpha(img)
    cleaned = decontaminate_edges(cleaned, trim_halo_px=trim_halo_px, despill_green=despill_green)
    return despeckle_alpha(cleaned)


def measure_sprite_artifacts(
    img: Image.Image,
    *,
    alpha_threshold: int = 10,
    min_island_pixels: int = 64,
    min_island_ratio: float = 0.002,
    max_cutoff_pixels: int = 512,
    white_thresh: int = 210,
    low_alpha_max: int = 80,
) -> dict[str, Any]:
    """Measure alpha specks, white fringe, low-alpha dust, and resolution metrics for a sprite."""
    rgba = img.convert("RGBA")
    arr = np.asarray(rgba, dtype=np.uint8)
    h, w = arr.shape[:2]
    a = arr[:, :, 3]
    r, g, b = arr[:, :, 0], arr[:, :, 1], arr[:, :, 2]

    opaque_mask = a > alpha_threshold
    opaque_pixels = int(np.sum(opaque_mask))
    total_pixels = max(1, w * h)
    denom = max(1, opaque_pixels)

    semi_pixels = int(np.sum((a > 0) & (a < 250)))
    low_alpha_pixels = int(np.sum((a > 0) & (a <= low_alpha_max)))
    white_fringe_pixels = int(
        np.sum((a > alpha_threshold) & (a < 245) & (r >= white_thresh) & (g >= white_thresh) & (b >= white_thresh))
    )

    stray_islands = 0
    total_components = 0
    if opaque_pixels > 0:
        labeled, total_components = _label_connected_components(opaque_mask)
        if total_components > 1:
            counts = np.bincount(labeled.ravel())
            counts[0] = 0
            max_area = int(counts.max())
            cutoff = _speck_cutoff(max_area, min_island_pixels, min_island_ratio, max_cutoff_pixels)
            small_mask = (counts > 0) & (counts < cutoff)
            small_mask[int(counts.argmax())] = False
            stray_islands = int(np.sum(small_mask))

    return {
        "width": w,
        "height": h,
        "opaque_pixels": opaque_pixels,
        "opaque_ratio": round(opaque_pixels / total_pixels, 4),
        "semi_pixels": semi_pixels,
        "low_alpha_pixels": low_alpha_pixels,
        "low_alpha_ratio": round(low_alpha_pixels / denom, 5),
        "white_fringe_pixels": white_fringe_pixels,
        "white_fringe_ratio": round(white_fringe_pixels / denom, 5),
        "stray_islands": stray_islands,
        "total_components": total_components,
    }
