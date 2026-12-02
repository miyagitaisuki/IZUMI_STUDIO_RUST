#!/usr/bin/env python3
"""Hàm xử lý media bằng FFmpeg (thuần stdlib) cho style `genshin_teyvat_style`."""

from __future__ import annotations

import shutil
import subprocess
from pathlib import Path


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
    """Scale và center-crop media về chuẩn 1920x1080 @ 60fps."""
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


def apply_summer_pastel_grade(
    input_path: Path,
    output_path: Path,
) -> Path:
    """Áp dụng tông màu sáng trong, dịu nhẹ kiểu lookbook mùa hè."""
    output_path.parent.mkdir(parents=True, exist_ok=True)
    vf = (
        "eq=brightness=0.06:contrast=1.06:saturation=1.18,"
        "colorbalance=rs=0.04:gs=0.02:bs=0.10:rh=0.08:bh=0.08,"
        "format=yuv420p"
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
        "apply_summer_pastel_grade",
    )
    return output_path


def apply_polaroid_frame(
    input_path: Path,
    output_path: Path,
    bg_color: str = "#1E1B4B",
    tilt_deg: float = -3.0,
) -> Path:
    """Đóng khung ảnh/video thành thẻ Polaroid viền trắng nghiêng nhẹ trên nền sao đêm."""
    output_path.parent.mkdir(parents=True, exist_ok=True)
    rad = tilt_deg * 3.14159265 / 180.0
    filter_complex = (
        f"color=c={bg_color}:s=1920x1080:r=60[bg];"
        "[0:v]scale=1200:675,pad=1260:790:30:30:color=white,"
        f"rotate={rad:.5f}:c=none:ow=rotw({rad:.5f}):oh=roth({rad:.5f})[card];"
        "[bg][card]overlay=(W-w)/2:(H-h)/2:shortest=1,format=yuv420p[v]"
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
        "apply_polaroid_frame",
    )
    return output_path


def apply_vertical_split_reveal(
    clip_a: Path,
    clip_b: Path,
    output_path: Path,
    offset_sec: float = 1.5,
    duration_sec: float = 0.3,
) -> Path:
    """Mở từ dải dọc chính giữa sang hai bên (horzopen) như Vertical Strip Portal."""
    output_path.parent.mkdir(parents=True, exist_ok=True)
    filter_complex = (
        f"[0:v][1:v]xfade=transition=horzopen:duration={duration_sec:.3f}:offset={offset_sec:.3f}[v]"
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
        "apply_vertical_split_reveal",
    )
    return output_path
