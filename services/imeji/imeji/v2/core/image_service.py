"""Image compilation & post-processing pipeline optimized for 128x128 and 256x256 game assets."""

from __future__ import annotations

import io
import os
import shutil
import subprocess
import tempfile
from pathlib import Path
from typing import Any

import numpy as np
from PIL import Image, ImageFilter

from ..config.presets import PresetStore
from ..plugins.base import ImageRequest, ImageResult
from ..utils_local import remove_background_v2


def _pick(val: Any, preset_val: Any, fallback: Any) -> Any:
    if val is not None:
        return val
    if preset_val is not None:
        return preset_val
    return fallback


def choose_latent_size(target_w: int, target_h: int, preset: dict[str, Any]) -> tuple[int, int]:
    """Ensure VAE latent grid stays >= 48x48; skip downscale when target >= 512px."""
    if max(target_w, target_h) >= 512:
        gen_w = max(512, int(round(target_w / 64.0)) * 64)
        gen_h = max(512, int(round(target_h / 64.0)) * 64)
        return gen_w, gen_h

    if preset.get("gen_width") and preset.get("gen_height") and target_w == target_h:
        return int(preset["gen_width"]), int(preset["gen_height"])

    base = 384 if max(target_w, target_h) <= 128 else 512
    if target_w == target_h:
        return base, base
    scale = base / float(max(target_w, target_h))
    gen_w = max(256, int(round((target_w * scale) / 64.0)) * 64)
    gen_h = max(256, int(round((target_h * scale) / 64.0)) * 64)
    return gen_w, gen_h


def compile_image_request(payload: dict[str, Any], presets: PresetStore) -> tuple[ImageRequest, dict[str, Any]]:
    """Merge user payload + style_preset (preset wins over schema fallback when user omits field)."""
    preset_name = payload.get("style_preset")
    preset = presets.get_image_preset(preset_name) if preset_name else {}

    target_w = int(_pick(payload.get("width"), preset.get("default_width"), 128))
    target_h = int(_pick(payload.get("height"), preset.get("default_height"), 128))
    gen_w, gen_h = choose_latent_size(target_w, target_h, preset)

    transparent_bg = bool(_pick(payload.get("transparent_bg"), preset.get("transparent_bg"), False))
    bg_mode = str(
        _pick(payload.get("bg_mode"), preset.get("bg_mode"), "chroma_green" if transparent_bg else "none")
    )

    parts = [
        str(preset.get("prompt_prefix") or "").strip(),
        str(payload["prompt"]).strip(),
        str(preset.get("prompt_suffix") or "").strip(),
    ]
    if transparent_bg and bg_mode == "chroma_green":
        parts.append(str(preset.get("chroma_bg_prompt") or "solid bright chroma green #00FF00 background"))
    compiled_prompt = " ".join(p for p in parts if p)

    neg_parts = [
        str(preset.get("negative_prompt") or "").strip(),
        str(payload.get("negative_prompt") or "").strip(),
    ]
    compiled_neg = ", ".join(p for p in neg_parts if p)

    loras = list(preset.get("loras") or [])
    if payload.get("loras"):
        loras.extend(payload["loras"])

    asset_kind = str(_pick(payload.get("asset_kind"), preset.get("asset_kind"), "icon"))
    downscale_method = str(
        _pick(
            payload.get("downscale_method"),
            preset.get("downscale_method"),
            "nearest" if asset_kind == "pixel_art" else "lanczos",
        )
    )
    palette_colors = _pick(payload.get("palette_colors"), preset.get("palette_colors"), None)
    steps = int(_pick(payload.get("steps"), preset.get("steps"), 16))
    cfg_scale = float(_pick(payload.get("cfg_scale"), preset.get("cfg_scale"), 7.0))
    seed = int(_pick(payload.get("seed"), None, -1))
    model = str(_pick(payload.get("model"), preset.get("model"), "sd15_fp16"))

    req = ImageRequest(
        prompt=compiled_prompt,
        negative_prompt=compiled_neg,
        width=gen_w,
        height=gen_h,
        model=model,
        steps=steps,
        cfg_scale=cfg_scale,
        seed=seed,
        loras=loras,
        extra={"asset_kind": asset_kind},
    )
    post_plan = {
        "asset_kind": asset_kind,
        "target_w": target_w,
        "target_h": target_h,
        "downscale_method": downscale_method,
        "upscale_mode": str(_pick(payload.get("upscale_mode"), preset.get("upscale_mode"), "")).lower(),
        "transparent_bg": transparent_bg,
        "bg_mode": bg_mode,
        "palette_colors": int(palette_colors) if palette_colors is not None else None,
        "format": str(_pick(payload.get("format"), preset.get("format"), "png")).lower(),
    }
    return req, post_plan


def _quantize_opaque_rgba(img: Image.Image, n_colors: int) -> Image.Image:
    """Quantize RGBA image while preventing fully transparent pixels from consuming palette slots."""
    arr = np.asarray(img.convert("RGBA")).copy()
    alpha = arr[:, :, 3]
    opaque_mask = alpha > 10
    if not np.any(opaque_mask):
        return img

    # Fill transparent background pixels with the mean opaque color so MEDIANCUT focuses on foreground
    mean_rgb = arr[opaque_mask, :3].mean(axis=0).astype(np.uint8)
    rgb_filled = arr[:, :, :3].copy()
    rgb_filled[~opaque_mask] = mean_rgb

    q_rgb = (
        Image.fromarray(rgb_filled, mode="RGB")
        .quantize(colors=n_colors, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE)
        .convert("RGB")
    )
    out = np.asarray(q_rgb).copy()
    out[~opaque_mask] = 0
    rgba = np.dstack([out, alpha])
    return Image.fromarray(rgba, mode="RGBA")


def _find_realesrgan_bin() -> str | None:
    exe_name = "realesrgan-ncnn-vulkan.exe" if os.name == "nt" else "realesrgan-ncnn-vulkan"
    on_path = shutil.which(exe_name) or shutil.which("realesrgan-ncnn-vulkan")
    if on_path:
        return on_path
    imeji_root = Path(__file__).resolve().parents[3]
    cand = imeji_root / "tools" / "realesrgan" / exe_name
    return str(cand) if cand.is_file() else None


def _upscale_with_realesrgan(img: Image.Image, target_w: int, target_h: int) -> Image.Image | None:
    """Upscale ảnh nhỏ hơn đích bằng realesrgan-ncnn-vulkan; trả None nếu thiếu binary hoặc lỗi."""
    exe = _find_realesrgan_bin()
    if not exe:
        return None
    scale = 2 if (img.width * 2 >= target_w and img.height * 2 >= target_h) else 4
    with tempfile.TemporaryDirectory() as tmp:
        in_p = Path(tmp) / "in.png"
        out_p = Path(tmp) / "out.png"
        img.save(in_p, format="PNG")
        try:
            done = subprocess.run(
                [exe, "-i", str(in_p), "-o", str(out_p), "-s", str(scale)],
                capture_output=True, timeout=120,
            )
        except (OSError, subprocess.TimeoutExpired):
            return None
        if done.returncode != 0 or not out_p.is_file():
            return None
        with Image.open(out_p) as up:
            return up.convert("RGBA")


def postprocess_image(raw_result: ImageResult, post_plan: dict[str, Any]) -> dict[str, Any]:
    """Run CPU post-processing: BG removal, pixel-art/icon downscale, palette quantization, and thumbnail."""
    img = Image.open(io.BytesIO(raw_result.image_bytes)).convert("RGBA")

    transparent_bg = bool(post_plan.get("transparent_bg", False))
    bg_mode = str(post_plan.get("bg_mode", "none"))
    if transparent_bg and bg_mode != "none":
        img = remove_background_v2(img, mode=bg_mode)

    target_w = int(post_plan["target_w"])
    target_h = int(post_plan["target_h"])
    method = str(post_plan.get("downscale_method", "lanczos")).lower()

    upscale_mode = str(post_plan.get("upscale_mode", "")).lower()
    if upscale_mode == "realesrgan" and (img.width < target_w or img.height < target_h):
        up = _upscale_with_realesrgan(img, target_w, target_h)
        if up is not None:
            img = up

    if img.size != (target_w, target_h):
        if method == "nearest":
            img = img.resize((target_w, target_h), Image.Resampling.NEAREST)
        else:
            img = img.resize((target_w, target_h), Image.Resampling.LANCZOS)
            if max(target_w, target_h) <= 256 and not transparent_bg:
                img = img.convert("RGB").filter(
                    ImageFilter.UnsharpMask(radius=0.8, percent=75, threshold=2)
                ).convert("RGBA")

    palette_colors = post_plan.get("palette_colors")
    if palette_colors and int(palette_colors) >= 2:
        n_colors = max(2, min(int(palette_colors), 256))
        img = _quantize_opaque_rgba(img, n_colors)

    fmt = str(post_plan.get("format", "png")).lower()
    if fmt not in ("png", "webp"):
        fmt = "png"
    out_img = img if transparent_bg else img.convert("RGB")
    out_buf = io.BytesIO()
    if fmt == "webp":
        out_img.save(out_buf, format="WEBP", quality=92, method=4)
        mime = "image/webp"
    else:
        out_img.save(out_buf, format="PNG", optimize=True)
        mime = "image/png"

    thumb_side = min(128, max(64, max(target_w, target_h)))
    thumb = img.copy()
    thumb.thumbnail((thumb_side, thumb_side), Image.Resampling.LANCZOS)
    thumb_buf = io.BytesIO()
    thumb.save(thumb_buf, format="WEBP", quality=82)

    return {
        "file_bytes": out_buf.getvalue(),
        "thumb_bytes": thumb_buf.getvalue(),
        "thumb_ext": "webp",
        "format": fmt,
        "mime_type": mime,
        "width": target_w,
        "height": target_h,
        "transparent_bg": transparent_bg,
        "palette_colors": palette_colors,
    }
