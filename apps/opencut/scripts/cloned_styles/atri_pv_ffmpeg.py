#!/usr/bin/env python3
"""Hàm xử lý media bằng FFmpeg (thuần stdlib) cho style `atri_pv` trong OpenCut."""

from __future__ import annotations

import shutil
import subprocess
from pathlib import Path


def _ffmpeg_bin() -> str:
    exe = shutil.which("ffmpeg") or shutil.which("ffmpeg.exe")
    if not exe:
        raise RuntimeError("Không tìm thấy 'ffmpeg' trong PATH.")
    return exe


def fit_to_16_9(
    input_path: Path,
    output_path: Path,
    width: int = 1920,
    height: int = 1080,
    fps: int = 24,
) -> Path:
    """Scale và center-crop media về chuẩn 1920x1080 @ 24fps của style atri_pv."""
    output_path.parent.mkdir(parents=True, exist_ok=True)
    vf = (
        f"scale={width}:{height}:force_original_aspect_ratio=increase,"
        f"crop={width}:{height},fps={fps},format=yuv420p"
    )
    cmd = [
        _ffmpeg_bin(),
        "-y",
        "-i",
        str(input_path),
        "-vf",
        vf,
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        "-an",
        str(output_path),
    ]
    proc = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if proc.returncode != 0:
        raise RuntimeError(f"FFmpeg fit_to_16_9 lỗi:\n{proc.stderr.strip()}")
    return output_path


def apply_white_flash_transition(
    clip_a: Path,
    clip_b: Path,
    output_path: Path,
    flash_sec: float = 0.25,
) -> Path:
    """Nối 2 clip qua hiệu ứng flash trắng (fadewhite) đặc trưng của hồi mở màn."""
    output_path.parent.mkdir(parents=True, exist_ok=True)
    filter_complex = f"[0:v][1:v]xfade=transition=fadewhite:duration={flash_sec}:offset=0[v]"
    cmd = [
        _ffmpeg_bin(),
        "-y",
        "-i",
        str(clip_a),
        "-i",
        str(clip_b),
        "-filter_complex",
        filter_complex,
        "-map",
        "[v]",
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        str(output_path),
    ]
    proc = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if proc.returncode != 0:
        raise RuntimeError(f"FFmpeg xfade fadewhite lỗi:\n{proc.stderr.strip()}")
    return output_path


def mix_bgm_ducking(
    voice_path: Path,
    bgm_path: Path,
    output_path: Path,
    bgm_volume: float = 0.28,
    target_lufs: float = -16.0,
) -> Path:
    """Trộn voice + BGM với sidechain ducking và chuẩn hóa -16 LUFS."""
    output_path.parent.mkdir(parents=True, exist_ok=True)
    filter_complex = (
        f"[1:a]volume={bgm_volume}[bgm];"
        "[bgm][0:a]sidechaincompress=threshold=0.03:ratio=4:attack=20:release=250[ducked];"
        f"[0:a][ducked]amix=inputs=2:duration=first,loudnorm=I={target_lufs}:TP=-1.0:LRA=11[a]"
    )
    cmd = [
        _ffmpeg_bin(),
        "-y",
        "-i",
        str(voice_path),
        "-i",
        str(bgm_path),
        "-filter_complex",
        filter_complex,
        "-map",
        "[a]",
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        str(output_path),
    ]
    proc = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if proc.returncode != 0:
        raise RuntimeError(f"FFmpeg mix_bgm_ducking lỗi:\n{proc.stderr.strip()}")
    return output_path
