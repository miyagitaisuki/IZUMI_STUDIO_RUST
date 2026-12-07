"""0-VND local post-processing: chroma-green + rembg background removal, despeckle & edge decontamination, sheet slicing, 1432x2000 foot anchoring, Auto-QC, and PNG/WebP export."""

from __future__ import annotations

import json
import subprocess
import tempfile
from collections import deque
from pathlib import Path
from typing import Any

import numpy as np
from PIL import Image

from .config import BASE_DIR, RAW_DIR


def compute_phash(img: Image.Image) -> str:
    """Compute a 64-bit perceptual difference/average hash as a 16-char hex string."""
    gray = img.convert("L").resize((9, 8), Image.Resampling.LANCZOS)
    arr = np.asarray(gray, dtype=np.float32)
    diff = arr[:, 1:] > arr[:, :-1]
    bits = diff.flatten()
    val = 0
    for b in bits:
        val = (val << 1) | int(bool(b))
    return f"{val:016x}"


from .alpha_clean import (  # noqa: F401
    _label_connected_components,
    _speck_cutoff,
    clean_sprite_alpha,
    decontaminate_edges,
    despeckle_alpha,
    measure_sprite_artifacts,
)


def remove_bg_chroma_green(
    img: Image.Image,
    *,
    green_dominance: int = 35,
    min_green: int = 90,
    despill: bool = True,
    clean_edges: bool = True,
) -> Image.Image:
    """Remove pure chroma-green background and optionally despill/clean edge fringing and specks."""
    rgba = img.convert("RGBA")
    arr = np.asarray(rgba, dtype=np.int16)
    r, g, b, a = arr[:, :, 0], arr[:, :, 1], arr[:, :, 2], arr[:, :, 3]

    max_rb = np.maximum(r, b)
    green_excess = g - max_rb

    # Pure green screen mask + pale-green enclosed hair gaps
    bg_mask = ((g >= min_green) & (green_excess >= green_dominance)) | (
        (g >= 140) & (green_excess >= 12)
    )
    soft_mask = (g >= min_green - 20) & (green_excess >= green_dominance // 2) & (~bg_mask)

    out = arr.copy()
    out[bg_mask, 3] = 0

    if np.any(soft_mask):
        # Feather alpha on semi-green fringe pixels
        factor = np.clip(
            1.0 - (green_excess[soft_mask] - green_dominance // 2) / max(1, green_dominance // 2),
            0.0,
            1.0,
        )
        out[soft_mask, 3] = np.clip((a[soft_mask] * factor), 0, 255).astype(np.int16)

    if despill:
        fringe = (green_excess > 0) & (out[:, :, 3] > 0)
        out[fringe, 1] = max_rb[fringe]

    cleaned = Image.fromarray(np.clip(out, 0, 255).astype(np.uint8), mode="RGBA")
    if clean_edges:
        cleaned = clean_sprite_alpha(cleaned, trim_halo_px=1, despill_green=despill)
    return cleaned


def remove_bg_rembg(img: Image.Image, *, clean_edges: bool = True) -> Image.Image:
    """Fallback background removal using rembg (lazy-imported) with optional despeckle & edge cleanup."""
    try:
        from rembg import remove  # type: ignore
    except ImportError as exc:
        raise RuntimeError("rembg is not installed. Install with `pip install rembg`.") from exc
    cleaned = remove(img.convert("RGBA")).convert("RGBA")
    if clean_edges:
        cleaned = clean_sprite_alpha(cleaned, trim_halo_px=1, despill_green=False)
    return cleaned


def remove_background(img: Image.Image, mode: str = "chroma_green", *, clean_edges: bool = True) -> Image.Image:
    """Remove background using the specified mode ('chroma_green', 'rembg', or 'none')."""
    if mode == "chroma_green":
        return remove_bg_chroma_green(img, clean_edges=clean_edges)
    if mode == "rembg":
        return remove_bg_rembg(img, clean_edges=clean_edges)
    if mode == "none":
        return img.convert("RGBA")
    raise ValueError(f"Unsupported background removal mode: {mode}")


def _alpha_bbox(img: Image.Image, alpha_threshold: int = 10) -> tuple[int, int, int, int] | None:
    arr = np.asarray(img.convert("RGBA"))
    ys, xs = np.where(arr[:, :, 3] > alpha_threshold)
    if xs.size == 0 or ys.size == 0:
        return None
    return int(xs.min()), int(ys.min()), int(xs.max()) + 1, int(ys.max()) + 1


def align_foot_to_canvas(
    sprite: Image.Image,
    *,
    target_w: int = 1432,
    target_h: int = 2000,
    bottom_margin: int = 20,
    top_margin: int = 40,
    side_margin: int = 40,
) -> tuple[Image.Image, dict[str, Any]]:
    """Crop tight to opaque character bounds, scale proportionally, and anchor feet to canvas bottom."""
    rgba = sprite.convert("RGBA")
    bbox = _alpha_bbox(rgba)
    if bbox is None:
        empty = Image.new("RGBA", (target_w, target_h), (0, 0, 0, 0))
        return empty, {"empty": True, "canvas": [target_w, target_h]}

    cropped = rgba.crop(bbox)
    cw, ch = cropped.size
    avail_w = max(1, target_w - 2 * side_margin)
    avail_h = max(1, target_h - top_margin - bottom_margin)
    scale = min(avail_w / cw, avail_h / ch)

    new_w = max(1, int(round(cw * scale)))
    new_h = max(1, int(round(ch * scale)))
    resized = cropped.resize((new_w, new_h), Image.Resampling.LANCZOS)

    canvas = Image.new("RGBA", (target_w, target_h), (0, 0, 0, 0))
    paste_x = (target_w - new_w) // 2
    paste_y = target_h - bottom_margin - new_h
    canvas.paste(resized, (paste_x, paste_y), resized)

    meta = {
        "empty": False,
        "canvas": [target_w, target_h],
        "paste_xy": [paste_x, paste_y],
        "sprite_size": [new_w, new_h],
        "source_crop_size": [cw, ch],
        "upscale_factor": round(scale, 3),
        "foot_y": target_h - bottom_margin,
    }
    return canvas, meta


def slice_sprite_sheet(
    sheet_img: Image.Image,
    *,
    rows: int,
    cols: int,
    bg_mode: str = "chroma_green",
    target_w: int = 1432,
    target_h: int = 2000,
) -> list[tuple[Image.Image, dict[str, Any]]]:
    """Slice a grid sprite sheet into aligned 1432x2000 RGBA character frames."""
    if rows <= 0 or cols <= 0:
        raise ValueError("rows and cols must be positive integers.")
    w, h = sheet_img.size
    cell_w = w // cols
    cell_h = h // rows

    results: list[tuple[Image.Image, dict[str, Any]]] = []
    for r in range(rows):
        for c in range(cols):
            box = (c * cell_w, r * cell_h, (c + 1) * cell_w, (r + 1) * cell_h)
            cell = sheet_img.crop(box)
            clean = remove_background(cell, mode=bg_mode)
            aligned, meta = align_foot_to_canvas(clean, target_w=target_w, target_h=target_h)
            meta["grid_rc"] = [r, c]
            results.append((aligned, meta))
    return results


def detect_sprite_boxes(clean_rgba: Image.Image, *, min_area_ratio: float = 0.015) -> list[tuple[int, int, int, int]]:
    """Detect individual non-overlapping character bounding boxes from a transparent RGBA sheet."""
    arr = np.asarray(clean_rgba.convert("RGBA"))
    h, w = arr.shape[:2]
    scale = 2
    sw, sh = max(1, w // scale), max(1, h // scale)
    small = np.asarray(clean_rgba.resize((sw, sh), Image.Resampling.NEAREST))[:, :, 3] > 15

    visited = np.zeros_like(small, dtype=bool)
    raw_boxes: list[tuple[int, int, int, int]] = []
    min_pixels = int(sw * sh * min_area_ratio)

    for y in range(sh):
        for x in range(sw):
            if small[y, x] and not visited[y, x]:
                q = deque([(y, x)])
                visited[y, x] = True
                x0 = x1 = x
                y0 = y1 = y
                cnt = 0
                while q:
                    cy, cx = q.popleft()
                    cnt += 1
                    if cx < x0:
                        x0 = cx
                    if cx > x1:
                        x1 = cx
                    if cy < y0:
                        y0 = cy
                    if cy > y1:
                        y1 = cy
                    for ny in range(max(0, cy - 1), min(sh, cy + 2)):
                        for nx in range(max(0, cx - 1), min(sw, cx + 2)):
                            if small[ny, nx] and not visited[ny, nx]:
                                visited[ny, nx] = True
                                q.append((ny, nx))
                if cnt < min_pixels:
                    continue
                bx0 = max(0, x0 * scale - 2)
                by0 = max(0, y0 * scale - 2)
                bx1 = min(w, (x1 + 1) * scale + 2)
                by1 = min(h, (y1 + 1) * scale + 2)
                # Filter out solid white placeholder rectangles
                crop_rgb = arr[by0:by1, bx0:bx1, :3]
                crop_a = arr[by0:by1, bx0:bx1, 3] > 15
                if np.any(crop_a):
                    white_ratio = float(np.mean(np.all(crop_rgb[crop_a] >= 245, axis=1)))
                    if white_ratio > 0.85:
                        continue
                raw_boxes.append((bx0, by0, bx1, by1))

    if not raw_boxes:
        return []

    # Sort in reading order (row bands top-to-bottom, then left-to-right)
    raw_boxes.sort(key=lambda b: (b[1] + b[3]) / 2.0)
    rows: list[list[tuple[int, int, int, int]]] = []
    row_thresh = h * 0.20
    for box in raw_boxes:
        cy = (box[1] + box[3]) / 2.0
        if not rows or abs(cy - ((rows[-1][0][1] + rows[-1][0][3]) / 2.0)) > row_thresh:
            rows.append([box])
        else:
            rows[-1].append(box)

    ordered: list[tuple[int, int, int, int]] = []
    for r_boxes in rows:
        r_boxes.sort(key=lambda b: (b[0] + b[2]) / 2.0)
        ordered.extend(r_boxes)
    return ordered


def slice_sprite_sheet_smart(
    sheet_img: Image.Image,
    *,
    rows: int = 2,
    cols: int = 3,
    bg_mode: str = "chroma_green",
    target_w: int = 1432,
    target_h: int = 2000,
) -> list[tuple[Image.Image, dict[str, Any]]]:
    """Slice a sprite sheet using alpha-island detection (falls back to grid if <2 islands)."""
    if bg_mode != "none":
        clean_sheet = remove_background(sheet_img, mode=bg_mode)
        boxes = detect_sprite_boxes(clean_sheet)
        if len(boxes) >= 2:
            results: list[tuple[Image.Image, dict[str, Any]]] = []
            for idx, box in enumerate(boxes):
                cell = clean_sheet.crop(box)
                aligned, meta = align_foot_to_canvas(cell, target_w=target_w, target_h=target_h)
                meta["island_index"] = idx
                meta["source_box"] = list(box)
                results.append((aligned, meta))
            return results
    return slice_sprite_sheet(sheet_img, rows=rows, cols=cols, bg_mode=bg_mode, target_w=target_w, target_h=target_h)


def auto_qc_image(
    img: Image.Image,
    *,
    expected_size: tuple[int, int] | None = None,
    min_opaque_ratio: float = 0.03,
    max_opaque_ratio: float = 0.96,
    check_foot_anchor: bool = False,
    expected_foot_margin: int = 20,
    check_sprite_quality: bool = False,
    min_dimension_px: int = 512,
    max_stray_islands: int = 0,
    max_white_fringe_ratio: float = 0.015,
    max_low_alpha_ratio: float = 0.03,
) -> tuple[bool, dict[str, Any]]:
    """Run automated quality checks (dimensions, alpha coverage, foot anchor, sprite artifacts, pHash)."""
    rgba = img.convert("RGBA")
    w, h = rgba.size
    reasons: list[str] = []

    if expected_size is not None and (w, h) != expected_size:
        reasons.append(f"size_mismatch: got {w}x{h}, expected {expected_size[0]}x{expected_size[1]}")

    metrics = measure_sprite_artifacts(rgba)
    opaque_ratio = float(metrics["opaque_ratio"])
    if opaque_ratio < min_opaque_ratio:
        reasons.append(f"opaque_too_low: {opaque_ratio:.4f} < {min_opaque_ratio}")
    if (check_foot_anchor or check_sprite_quality) and opaque_ratio > max_opaque_ratio:
        reasons.append(f"opaque_too_high_bg_not_removed: {opaque_ratio:.4f} > {max_opaque_ratio}")

    bbox = _alpha_bbox(rgba)
    foot_y = bbox[3] if bbox is not None else None
    if check_foot_anchor:
        if bbox is None:
            reasons.append("empty_sprite")
        else:
            expected_foot_y = h - expected_foot_margin
            if abs(bbox[3] - expected_foot_y) > 25:
                reasons.append(f"foot_anchor_misaligned: foot_y={bbox[3]}, expected~{expected_foot_y}")

    if check_sprite_quality:
        if min(w, h) < min_dimension_px:
            reasons.append(f"resolution_too_low: {w}x{h} (min side < {min_dimension_px}px)")
        if int(metrics["stray_islands"]) > max_stray_islands:
            reasons.append(
                f"stray_alpha_islands: {metrics['stray_islands']} > {max_stray_islands}"
            )
        if float(metrics["white_fringe_ratio"]) > max_white_fringe_ratio:
            reasons.append(
                f"white_fringe_too_high: {metrics['white_fringe_ratio']:.5f} > {max_white_fringe_ratio}"
            )
        if float(metrics["low_alpha_ratio"]) > max_low_alpha_ratio:
            reasons.append(
                f"low_alpha_dust_too_high: {metrics['low_alpha_ratio']:.5f} > {max_low_alpha_ratio}"
            )

    phash = compute_phash(rgba)
    report = {
        "passed": len(reasons) == 0,
        "width": w,
        "height": h,
        "opaque_ratio": round(opaque_ratio, 4),
        "foot_y": foot_y,
        "stray_islands": metrics["stray_islands"],
        "white_fringe_ratio": metrics["white_fringe_ratio"],
        "low_alpha_ratio": metrics["low_alpha_ratio"],
        "phash": phash,
        "reasons": reasons,
    }
    return len(reasons) == 0, report


def reject_to_raw(
    img: Image.Image,
    filename: str,
    report: dict[str, Any],
    raw_dir: Path = RAW_DIR,
) -> Path:
    """Save rejected image and QC report JSON into raw/rejected/."""
    rejected_dir = raw_dir / "rejected"
    rejected_dir.mkdir(parents=True, exist_ok=True)
    img_path = rejected_dir / filename
    img.save(img_path, format="PNG")
    report_path = rejected_dir / f"{Path(filename).stem}_qc.json"
    report_path.write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
    return img_path


def export_png_webp(
    img: Image.Image,
    out_dir: Path,
    stem: str,
    *,
    webp_quality: int = 88,
) -> dict[str, Any]:
    """Export both lossless PNG and optimized WebP files."""
    out_dir.mkdir(parents=True, exist_ok=True)
    png_path = out_dir / f"{stem}.png"
    webp_path = out_dir / f"{stem}.webp"
    img.save(png_path, format="PNG")
    img.save(webp_path, format="WEBP", quality=webp_quality)
    return {
        "png_path": png_path,
        "webp_path": webp_path,
        "png_bytes": png_path.stat().st_size,
        "webp_bytes": webp_path.stat().st_size,
    }


def find_realesrgan_exe(base_dir: Path = BASE_DIR) -> Path | None:
    """Locate portable realesrgan-ncnn-vulkan.exe under tools/realesrgan/."""
    tools_dir = base_dir / "tools" / "realesrgan"
    if not tools_dir.exists():
        return None
    direct = tools_dir / "realesrgan-ncnn-vulkan.exe"
    if direct.is_file():
        return direct
    for p in tools_dir.rglob("realesrgan-ncnn-vulkan.exe"):
        if p.is_file():
            return p
    return None


def upscale_with_realesrgan(
    img_bytes: bytes,
    *,
    scale: int = 2,
    model_name: str = "realesr-animevideov3",
    base_dir: Path = BASE_DIR,
) -> bytes:
    """Upscale PNG bytes locally via realesrgan-ncnn-vulkan (0 VND, GPU Vulkan)."""
    if scale <= 1:
        return img_bytes
    exe = find_realesrgan_exe(base_dir)
    if exe is None:
        return img_bytes

    with tempfile.TemporaryDirectory() as tmp:
        tmp_dir = Path(tmp)
        in_path = tmp_dir / "in.png"
        out_path = tmp_dir / "out.png"
        in_path.write_bytes(img_bytes)
        cmd = [
            str(exe),
            "-i",
            str(in_path),
            "-o",
            str(out_path),
            "-s",
            str(int(scale)),
            "-n",
            model_name,
        ]
        res = subprocess.run(cmd, cwd=str(exe.parent), capture_output=True, text=True, timeout=120, check=False)
        if res.returncode != 0 or not out_path.is_file():
            raise RuntimeError(f"Real-ESRGAN failed (code {res.returncode}): {res.stderr or res.stdout}")
        return out_path.read_bytes()
