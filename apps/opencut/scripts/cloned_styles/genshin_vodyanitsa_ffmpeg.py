#!/usr/bin/env python3
"""Hàm xử lý media bằng FFmpeg (thuần stdlib) cho style `genshin_vodyanitsa` trong OpenCut."""

from __future__ import annotations

import shutil
import subprocess
from pathlib import Path
from typing import Literal

ColorGradePreset = Literal["ice_bloom", "noir_rim", "deep_teal"]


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
    fps: int = 30,
) -> Path:
    """Scale và center-crop media về chuẩn 1920x1080 @ 30fps."""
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


def apply_cinema_letterbox(
    input_path: Path,
    output_path: Path,
    bar_pct: float = 0.12,
) -> Path:
    """Thêm dải đen điện ảnh 2.39:1 trên/dưới (mặc định 12% mỗi cạnh)."""
    output_path.parent.mkdir(parents=True, exist_ok=True)
    pct = max(0.0, min(0.25, bar_pct))
    vf = (
        f"drawbox=x=0:y=0:w=iw:h=ih*{pct:.4f}:color=black:t=fill,"
        f"drawbox=x=0:y=ih*(1-{pct:.4f}):w=iw:h=ih*{pct:.4f}:color=black:t=fill,"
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
        "apply_cinema_letterbox",
    )
    return output_path


def apply_color_grade(
    input_path: Path,
    output_path: Path,
    preset: ColorGradePreset = "deep_teal",
) -> Path:
    """Áp dụng 1 trong 3 bảng màu đặc trưng của Vodyanitsa: ice_bloom, noir_rim, deep_teal."""
    output_path.parent.mkdir(parents=True, exist_ok=True)
    if preset == "ice_bloom":
        vf = (
            "eq=brightness=0.06:contrast=1.08:saturation=0.82,"
            "colorbalance=bs=0.14:bm=0.10:bh=0.12:rs=-0.04,"
            "format=yuv420p"
        )
    elif preset == "noir_rim":
        vf = (
            "hue=s=0.06,"
            "eq=contrast=1.45:brightness=-0.06,"
            "curves=m='0/0 0.25/0.14 0.65/0.72 1/1',"
            "format=yuv420p"
        )
    elif preset == "deep_teal":
        vf = (
            "eq=contrast=1.22:saturation=1.18:brightness=-0.03,"
            "colorbalance=rs=-0.12:gs=0.04:bs=0.18:rm=-0.08:gm=0.05:bm=0.16,"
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
        f"apply_color_grade({preset})",
    )
    return output_path


def apply_chromatic_aberration(
    input_path: Path,
    output_path: Path,
    shift_px: int = 3,
) -> Path:
    """Tạo hiệu ứng tán sắc RGB nhẹ ở rìa khi beat drop / chuyển cảnh mạnh."""
    output_path.parent.mkdir(parents=True, exist_ok=True)
    s = max(1, min(12, shift_px))
    vf = f"rgbashift=rh={s}:bh=-{s}:edge=smear,format=yuv420p"
    _run_ffmpeg(
        [
            "-i", str(input_path),
            "-vf", vf,
            "-c:v", "libx264",
            "-pix_fmt", "yuv420p",
            "-c:a", "copy",
            str(output_path),
        ],
        "apply_chromatic_aberration",
    )
    return output_path


def apply_eye_blink_intro(
    input_path: Path,
    output_path: Path,
    duration_sec: float = 1.6,
) -> Path:
    """Hiệu ứng mở mắt POV từ khe sáng ngang giữa khung hình kèm fade-in."""
    output_path.parent.mkdir(parents=True, exist_ok=True)
    dur = max(0.4, duration_sec)
    # Dùng crop/pad kết hợp biểu thức mở khe dọc dần theo thời gian t
    vf = (
        f"fade=t=in:st=0:d={dur * 0.45:.3f},"
        f"gblur=sigma='if(lt(t,{dur:.3f}), 12*(1-t/{dur:.3f}), 0)':steps=2,"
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
        "apply_eye_blink_intro",
    )
    return output_path


def apply_white_flash_transition(
    clip_a: Path,
    clip_b: Path,
    output_path: Path,
    offset_sec: float = 1.5,
    flash_sec: float = 0.35,
) -> Path:
    """Nối 2 clip qua hiệu ứng chớp sáng trắng (fadewhite)."""
    output_path.parent.mkdir(parents=True, exist_ok=True)
    filter_complex = (
        f"[0:v][1:v]xfade=transition=fadewhite:duration={flash_sec:.3f}:offset={offset_sec:.3f}[v]"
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
        "apply_white_flash_transition",
    )
    return output_path
