"""Unit tests for Image 128/256 postprocess and Audio DSP (equal-power loop crossfade, -14 LUFS, OGG/waveform)."""

from __future__ import annotations

import io
from pathlib import Path

import numpy as np
from PIL import Image

from imeji.v2.config.presets import PresetStore
from imeji.v2.core.audio_dsp import (
    encode_audio_bytes,
    make_seamless_loop,
    normalize_loudness_lufs,
    render_waveform_png,
    trim_silence,
)
from imeji.v2.core.image_service import choose_latent_size, compile_image_request, postprocess_image
from imeji.v2.plugins.mock_providers import MockImageProvider


def test_latent_safe_sizing_and_pixel_art_postprocess():
    presets = PresetStore(Path("config/presets"))
    assert choose_latent_size(128, 128, {}) == (384, 384)
    assert choose_latent_size(256, 256, {}) == (512, 512)
    # Extensibility: >= 512 skips downscale
    assert choose_latent_size(512, 512, {}) == (512, 512)
    assert choose_latent_size(768, 512, {}) == (768, 512)

    req, plan = compile_image_request(
        {
            "prompt": "medieval iron sword",
            "width": 128,
            "height": 128,
            "asset_kind": "pixel_art",
            "style_preset": "pixel_art_16bit",
            "loras": [{"name": "pixel_sd15", "weight": 0.75}],
            "seed": 42,
        },
        presets,
    )
    assert req.width == 384 and req.height == 384
    assert len(req.loras) == 1
    assert "chroma green" in req.prompt.lower()

    raw = MockImageProvider().generate(req)
    out = postprocess_image(raw, plan)
    assert out["width"] == 128 and out["height"] == 128
    assert out["format"] == "png"
    assert len(out["thumb_bytes"]) > 0

    final_img = Image.open(io.BytesIO(out["file_bytes"]))
    assert final_img.size == (128, 128)
    assert final_img.mode == "RGBA"
    # Corners must be transparent after chroma-green removal
    assert final_img.getpixel((0, 0))[3] == 0
    # Quantized opaque RGB palette should be <= 32 colors
    arr = np.asarray(final_img)
    opaque_rgb = arr[arr[:, :, 3] > 200][:, :3]
    unique_colors = np.unique(opaque_rgb, axis=0)
    assert len(unique_colors) <= 32


def test_audio_seamless_loop_lufs_and_waveform():
    sr = 32000
    # Generate 11.5s continuous 440Hz sine (10.0s target + 1.5s crossfade padding)
    dur = 11.5
    n = int(sr * dur)
    t = np.linspace(0.0, dur, n, endpoint=False, dtype=np.float32)
    sig = 0.25 * np.sin(2.0 * np.pi * 440.0 * t)

    looped = make_seamless_loop(sig, sr, crossfade_ms=1500)
    assert looped.shape[0] == int(sr * 10.0)
    # Seam continuity: difference between last sample and first sample should be small (no click/pop)
    seam_jump = abs(float(looped[0]) - float(looped[-1]))
    assert seam_jump < 0.15

    # Silence trim
    padded = np.concatenate([np.zeros(8000, dtype=np.float32), sig[:4000], np.zeros(8000, dtype=np.float32)])
    trimmed = trim_silence(padded, sr, threshold_db=-45.0, pad_ms=10)
    assert trimmed.shape[0] < padded.shape[0]
    assert trimmed.shape[0] >= 4000

    # Loudness normalization (-14 LUFS with -1 dBFS ceiling); 10s clip must use real BS.1770 (pyloudnorm or ffmpeg)
    normed, method = normalize_loudness_lufs(looped, sr, target_lufs=-14.0, true_peak_db=-1.0)
    assert method in ("pyloudnorm_bs1770", "ffmpeg_loudnorm")
    assert float(np.max(np.abs(normed))) <= 0.90

    # OGG encode & waveform PNG
    ogg_bytes, fmt, mime = encode_audio_bytes(normed, sr, fmt="ogg")
    assert fmt == "ogg" and mime == "audio/ogg"
    assert len(ogg_bytes) > 500

    wave_png = render_waveform_png(normed)
    wimg = Image.open(io.BytesIO(wave_png))
    assert wimg.size == (256, 64)
