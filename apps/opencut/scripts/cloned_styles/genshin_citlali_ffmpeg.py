#!/usr/bin/env python3
"""Hàm xử lý media bằng FFmpeg (thuần stdlib) cho style `genshin_citlali` trong OpenCut."""

from __future__ import annotations

import shutil
import subprocess
from pathlib import Path
from typing import Literal

CitlaliGradePreset = Literal["pastel_pink", "synthwave_neon"]


def _ffmpeg_bin() -> str:
    exe = shutil.which("ffmpeg") or shutil.which("ffmpeg.exe")
    if not exe:
        raise RuntimeError("Không tìm thấy 'ffmpeg' trong PATH.")
    return exe


def _run_ffmpeg(args: list[str], label: str) -> None:
    cmd = [_ffmpeg_bin(), "-y", *args]
    proc = subprocess.run(
        cmd,
        shell=False,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if proc.returncode != 0:
        raise RuntimeError(f"FFmpeg {label} lỗi:\n{proc.stderr.strip()}")


def fit_to_16_9(
    input_path: Path,
    output_path: Path,
    width: int = 1920,
    height: int = 1080,
    fps: int = 60,
) -> Path:
    """Scale và center-crop media về chuẩn 1920x1080 @ 60fps của style genshin_citlali."""
    output_path.parent.mkdir(parents=True, exist_ok=True)
    vf = (
        f"scale={width}:{height}:force_original_aspect_ratio=increase,"
        f"crop={width}:{height},fps={fps},format=yuv420p"
    )
    _run_ffmpeg(
        [
            "-i", str(input_path),
            "-vf", vf,
            "-c:v", "libx264",
            "-pix_fmt", "yuv420p",
            "-an",
            str(output_path),
        ],
        "fit_to_16_9",
    )
    return output_path


def apply_synthwave_grade(
    input_path: Path,
    output_path: Path,
    preset: CitlaliGradePreset = "pastel_pink",
) -> Path:
    """Áp dụng tông màu Pastel Pink hoặc Synthwave Neon đặc trưng của Citlali."""
    output_path.parent.mkdir(parents=True, exist_ok=True)
    if preset == "pastel_pink":
        vf = (
            "eq=brightness=0.05:contrast=1.08:saturation=1.22,"
            "colorbalance=rs=0.14:gs=-0.04:bs=0.12:rm=0.10:bm=0.14,"
            "format=yuv420p"
        )
    elif preset == "synthwave_neon":
        vf = (
            "eq=contrast=1.24:saturation=1.35:brightness=-0.02,"
            "colorbalance=rs=0.08:gs=-0.08:bs=0.20:rh=0.12:bh=0.18,"
            "format=yuv420p"
        )
    else:
        raise ValueError(f"Preset không hỗ trợ: {preset}")

    _run_ffmpeg(
        [
            "-i", str(input_path),
            "-vf", vf,
            "-c:v", "libx264",
            "-pix_fmt", "yuv420p",
            "-c:a", "copy",
            str(output_path),
        ],
        f"apply_synthwave_grade({preset})",
    )
    return output_path


def apply_impact_flash(
    input_path: Path,
    output_path: Path,
    flash_at_sec: float = 0.0,
    duration_sec: float = 0.1,
    color: str = "#FEF08A",
) -> Path:
    """Chèn khung hình chớp sáng (impact frame) ngắn đúng nhịp beat."""
    output_path.parent.mkdir(parents=True, exist_ok=True)
    t0 = max(0.0, flash_at_sec)
    t1 = t0 + max(0.03, duration_sec)
    vf = (
        f"drawbox=x=0:y=0:w=iw:h=ih:color={color}@0.88:t=fill:"
        f"enable='between(t,{t0:.3f},{t1:.3f})',format=yuv420p"
    )
    _run_ffmpeg(
        [
            "-i", str(input_path),
            "-vf", vf,
            "-c:v", "libx264",
            "-pix_fmt", "yuv420p",
            "-c:a", "copy",
            str(output_path),
        ],
        "apply_impact_flash",
    )
    return output_path


def apply_retro_window_pip(
    input_path: Path,
    output_path: Path,
    bg_color: str = "#4C1D95",
    border_color: str = "#F5F3FF",
    scale_ratio: float = 0.68,
) -> Path:
    """Thu nhỏ video vào khung cửa sổ Retro OS viền sáng trên nền tím Synthwave."""
    output_path.parent.mkdir(parents=True, exist_ok=True)
    ratio = max(0.4, min(0.9, scale_ratio))
    w = int(round(1920 * ratio / 2) * 2)
    h = int(round(1080 * ratio / 2) * 2)
    filter_complex = (
        f"color=c={bg_color}:s=1920x1080:r=60[bg];"
        f"[0:v]scale={w}:{h},pad={w + 16}:{h + 44}:8:36:color={border_color}[win];"
        f"[bg][win]overlay=(W-w)/2-120:(H-h)/2:shortest=1,format=yuv420p[v]"
    )
    _run_ffmpeg(
        [
            "-i", str(input_path),
            "-filter_complex", filter_complex,
            "-map", "[v]",
            "-map", "0:a?",
            "-c:v", "libx264",
            "-pix_fmt", "yuv420p",
            "-c:a", "copy",
            str(output_path),
        ],
        "apply_retro_window_pip",
    )
    return output_path


def apply_iris_wipe_transition(
    clip_a: Path,
    clip_b: Path,
    output_path: Path,
    offset_sec: float = 1.5,
    wipe_sec: float = 0.25,
) -> Path:
    """Nối 2 clip qua hiệu ứng thu/mở vòng tròn đồng tâm (circleopen)."""
    output_path.parent.mkdir(parents=True, exist_ok=True)
    filter_complex = (
        f"[0:v][1:v]xfade=transition=circleopen:duration={wipe_sec:.3f}:offset={offset_sec:.3f}[v]"
    )
    _run_ffmpeg(
        [
            "-i", str(clip_a),
            "-i", str(clip_b),
            "-filter_complex", filter_complex,
            "-map", "[v]",
            "-c:v", "libx264",
            "-pix_fmt", "yuv420p",
            str(output_path),
        ],
        "apply_iris_wipe_transition",
    )
    return output_path
