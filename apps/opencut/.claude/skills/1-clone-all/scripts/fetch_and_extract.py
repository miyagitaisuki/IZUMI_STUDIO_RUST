#!/usr/bin/env python3
"""Tải video YouTube (tùy chọn theo khoảng thời gian), trích xuất metadata FFprobe,
phát hiện chuyển cảnh (scene detection), tách keyframes kèm timestamp chính xác
và ghép contact sheet phục vụ phân tích kỹ thuật (1-clone-all).
"""

from __future__ import annotations

import argparse
import json
import math
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any


def find_yt_dlp_cmd() -> list[str]:
    """Tìm lệnh chạy yt-dlp tương thích Windows (exe hoặc python -m yt_dlp)."""
    exe = shutil.which("yt-dlp") or shutil.which("yt-dlp.exe")
    if exe:
        return [exe]
    probe = subprocess.run(
        [sys.executable, "-m", "yt_dlp", "--version"],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if probe.returncode == 0:
        return [sys.executable, "-m", "yt_dlp"]
    raise RuntimeError(
        "Không tìm thấy 'yt-dlp' trong PATH hoặc module Python.\n"
        "Trên Windows, hãy cài đặt bằng một trong các lệnh sau:\n"
        "  pip install -U yt-dlp\n"
        "  hoặc: winget install yt-dlp.yt-dlp"
    )


def require_binary(name: str) -> str:
    """Kiểm tra binary (ffmpeg/ffprobe) có sẵn trong PATH."""
    path = shutil.which(name) or shutil.which(f"{name}.exe")
    if not path:
        raise RuntimeError(
            f"Không tìm thấy '{name}' trong PATH. Hãy cài đặt FFmpeg và thêm vào PATH."
        )
    return path


def normalize_section(section: str | None) -> str | None:
    """Chuẩn hóa chuỗi '00:15 - 01:00' thành '*00:15-01:00' cho yt-dlp."""
    if not section:
        return None
    cleaned = re.sub(r"\s+", "", section.strip())
    if not cleaned:
        return None
    if not cleaned.startswith("*"):
        cleaned = f"*{cleaned}"
    return cleaned


def parse_fps(rate_str: str | None) -> float:
    """Chuyển chuỗi '30000/1001' hoặc '30/1' thành float FPS."""
    if not rate_str or rate_str == "0/0":
        return 30.0
    if "/" in rate_str:
        num, den = rate_str.split("/", 1)
        d = float(den)
        return round(float(num) / d, 3) if d != 0 else 30.0
    return round(float(rate_str), 3)


def classify_aspect_ratio(width: int, height: int) -> str:
    """Phân loại tỷ lệ khung hình chuẩn."""
    if width <= 0 or height <= 0:
        return "other"
    ratio = width / height
    candidates = {
        "16:9": 16 / 9,
        "9:16": 9 / 16,
        "1:1": 1.0,
        "4:5": 4 / 5,
    }
    for label, target in candidates.items():
        if abs(ratio - target) < 0.06:
            return label
    return "other"


def download_video(
    url: str,
    out_video: Path,
    section: str | None,
    max_height: int,
) -> Path:
    """Tải video mẫu bằng yt-dlp (hỗ trợ cắt đoạn theo timestamp)."""
    yt_cmd = find_yt_dlp_cmd()
    fmt = (
        f"bv*[height<={max_height}][ext=mp4]+ba[ext=m4a]/"
        f"b[height<={max_height}][ext=mp4]/b[height<={max_height}]/b"
    )
    cmd = [
        *yt_cmd,
        "--no-playlist",
        "-f",
        fmt,
        "--merge-output-format",
        "mp4",
        "-o",
        str(out_video),
        "--force-overwrites",
    ]
    norm_sec = normalize_section(section)
    if norm_sec:
        cmd.extend(["--download-sections", norm_sec, "--force-keyframes-at-cuts"])
    cmd.append(url)

    proc = subprocess.run(
        cmd,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if proc.returncode != 0 or not out_video.exists():
        raise RuntimeError(
            f"yt-dlp tải video thất bại (code {proc.returncode}):\n{proc.stderr.strip()}"
        )
    return out_video


def inspect_metadata(video_path: Path, ffprobe_bin: str) -> dict[str, Any]:
    """Lấy metadata video & audio bằng ffprobe."""
    cmd = [
        ffprobe_bin,
        "-v",
        "quiet",
        "-print_format",
        "json",
        "-show_format",
        "-show_streams",
        str(video_path),
    ]
    proc = subprocess.run(
        cmd,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        check=True,
    )
    raw = json.loads(proc.stdout)
    streams = raw.get("streams", [])
    v_stream = next((s for s in streams if s.get("codec_type") == "video"), None)
    a_stream = next((s for s in streams if s.get("codec_type") == "audio"), None)
    if not v_stream:
        raise RuntimeError("Không tìm thấy luồng video trong file đã tải.")

    width = int(v_stream.get("width", 0))
    height = int(v_stream.get("height", 0))
    fps = parse_fps(v_stream.get("avg_frame_rate") or v_stream.get("r_frame_rate"))
    duration_sec = float(
        v_stream.get("duration") or raw.get("format", {}).get("duration") or 0.0
    )
    duration_ms = int(round(duration_sec * 1000))
    total_frames = int(round(duration_sec * fps))

    return {
        "width": width,
        "height": height,
        "fps": fps,
        "aspect_ratio": classify_aspect_ratio(width, height),
        "duration_sec": round(duration_sec, 3),
        "duration_ms": duration_ms,
        "total_frames": total_frames,
        "video_codec": v_stream.get("codec_name"),
        "audio": {
            "codec": a_stream.get("codec_name") if a_stream else None,
            "sample_rate": int(a_stream["sample_rate"])
            if a_stream and a_stream.get("sample_rate")
            else None,
            "channels": int(a_stream["channels"])
            if a_stream and a_stream.get("channels")
            else None,
        },
    }


def extract_scene_keyframes(
    video_path: Path,
    keyframes_dir: Path,
    ffmpeg_bin: str,
    threshold: float,
    fps: float,
    duration_sec: float,
) -> list[dict[str, Any]]:
    """Phát hiện điểm chuyển cảnh bằng FFmpeg và tách keyframes kèm timestamp."""
    keyframes_dir.mkdir(parents=True, exist_ok=True)
    pattern = str(keyframes_dir / "kf_%04d.png")

    vf = f"select='eq(n\\,0)+gt(scene\\,{threshold})',showinfo"
    cmd = [
        ffmpeg_bin,
        "-y",
        "-i",
        str(video_path),
        "-vf",
        vf,
        "-fps_mode",
        "vfr",
        pattern,
    ]
    proc = subprocess.run(
        cmd,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if proc.returncode != 0:
        raise RuntimeError(f"FFmpeg scene detection lỗi:\n{proc.stderr.strip()}")

    pts_times = [
        float(m.group(1))
        for m in re.finditer(r"pts_time:([0-9]+(?:\.[0-9]+)?)", proc.stderr)
    ]
    files = sorted(keyframes_dir.glob("kf_*.png"))

    # Nếu video ít cắt cảnh (<= 2 keyframes), lấy thêm mẫu định kỳ mỗi 2 giây
    if len(files) <= 2 and duration_sec > 3.0:
        for old in files:
            old.unlink(missing_ok=True)
        vf_periodic = "fps=0.5,showinfo"
        proc_p = subprocess.run(
            [ffmpeg_bin, "-y", "-i", str(video_path), "-vf", vf_periodic, pattern],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
        if proc_p.returncode == 0:
            pts_times = [
                float(m.group(1))
                for m in re.finditer(r"pts_time:([0-9]+(?:\.[0-9]+)?)", proc_p.stderr)
            ]
            files = sorted(keyframes_dir.glob("kf_*.png"))

    results: list[dict[str, Any]] = []
    for idx, fpath in enumerate(files):
        ts = pts_times[idx] if idx < len(pts_times) else 0.0
        ms = int(round(ts * 1000))
        frame = int(round(ts * fps))
        results.append(
            {
                "index": idx + 1,
                "file": str(fpath),
                "timestamp_sec": round(ts, 3),
                "timestamp_ms": ms,
                "frame": frame,
            }
        )
    return results


def build_contact_sheet(
    image_pattern: Path,
    count: int,
    out_sheet: Path,
    ffmpeg_bin: str,
    cols: int = 5,
    thumb_width: int = 384,
) -> Path | None:
    """Ghép nhiều ảnh thành 1 contact sheet gọn nhẹ để quan sát chuyển động."""
    if count <= 0:
        return None
    rows = max(1, math.ceil(count / cols))
    cmd = [
        ffmpeg_bin,
        "-y",
        "-i",
        str(image_pattern),
        "-vf",
        f"scale={thumb_width}:-1,tile={cols}x{rows}",
        "-frames:v",
        "1",
        str(out_sheet),
    ]
    proc = subprocess.run(
        cmd,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    return out_sheet if proc.returncode == 0 and out_sheet.exists() else None


def extract_transition_bursts(
    video_path: Path,
    keyframes: list[dict[str, Any]],
    trans_dir: Path,
    ffmpeg_bin: str,
    burst_fps: int,
    window_sec: float,
    max_transitions: int = 8,
) -> list[dict[str, Any]]:
    """Tại các điểm chuyển cảnh, cắt chuỗi frame 10-15 fps và ghép contact sheet."""
    trans_dir.mkdir(parents=True, exist_ok=True)
    sheets: list[dict[str, Any]] = []
    # Bỏ frame 0, lấy tối đa max_transitions điểm chuyển cảnh tiêu biểu
    candidates = [kf for kf in keyframes if kf["timestamp_sec"] > 0.2][:max_transitions]

    for idx, kf in enumerate(candidates, start=1):
        center = kf["timestamp_sec"]
        start = max(0.0, center - window_sec / 2)
        sub_dir = trans_dir / f"t_{idx:03d}"
        sub_dir.mkdir(parents=True, exist_ok=True)
        pattern = sub_dir / "f_%03d.png"

        cmd = [
            ffmpeg_bin,
            "-y",
            "-ss",
            f"{start:.3f}",
            "-t",
            f"{window_sec:.3f}",
            "-i",
            str(video_path),
            "-vf",
            f"fps={burst_fps}",
            str(pattern),
        ]
        subprocess.run(
            cmd,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
        burst_files = sorted(sub_dir.glob("f_*.png"))
        sheet_path = trans_dir / f"trans_{idx:03d}_sheet.jpg"
        built = build_contact_sheet(
            pattern, len(burst_files), sheet_path, ffmpeg_bin, cols=5, thumb_width=320
        )
        sheets.append(
            {
                "transition_index": idx,
                "center_ms": kf["timestamp_ms"],
                "center_frame": kf["frame"],
                "burst_fps": burst_fps,
                "frame_count": len(burst_files),
                "sheet_file": str(built) if built else None,
            }
        )
    return sheets


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Tải video YouTube và trích xuất dữ liệu phân tích cho skill 1-clone-all."
    )
    parser.add_argument("url", help="Link YouTube cần phân tích")
    parser.add_argument(
        "--section",
        default=None,
        help="Khoảng thời gian cần cắt, ví dụ: '00:15 - 01:00'",
    )
    parser.add_argument(
        "--out-dir",
        default=None,
        help="Thư mục lưu file tạm (mặc định tạo trong temp/1-clone-all)",
    )
    parser.add_argument(
        "--scene-threshold",
        type=float,
        default=0.3,
        help="Ngưỡng phát hiện chuyển cảnh FFmpeg (0.1 - 0.6, mặc định 0.3)",
    )
    parser.add_argument(
        "--burst-fps",
        type=int,
        default=12,
        help="FPS trích xuất chuỗi frame ngắn quanh chuyển cảnh (mặc định 12)",
    )
    parser.add_argument(
        "--burst-window",
        type=float,
        default=1.0,
        help="Độ dài cửa sổ giây quanh mỗi chuyển cảnh (mặc định 1.0s)",
    )
    parser.add_argument(
        "--max-height",
        type=int,
        default=1080,
        help="Độ phân giải tối đa khi tải về (mặc định 1080)",
    )
    args = parser.parse_args()

    ffmpeg_bin = require_binary("ffmpeg")
    ffprobe_bin = require_binary("ffprobe")

    out_dir = (
        Path(args.out_dir).resolve()
        if args.out_dir
        else Path(tempfile.gettempdir()) / "1-clone-all" / "latest"
    )
    out_dir.mkdir(parents=True, exist_ok=True)
    video_path = out_dir / "source.mp4"

    download_video(args.url, video_path, args.section, args.max_height)
    meta = inspect_metadata(video_path, ffprobe_bin)
    meta["source_url"] = args.url
    meta["section_range"] = args.section

    keyframes_dir = out_dir / "keyframes"
    keyframes = extract_scene_keyframes(
        video_path,
        keyframes_dir,
        ffmpeg_bin,
        args.scene_threshold,
        meta["fps"],
        meta["duration_sec"],
    )

    overview_sheet = build_contact_sheet(
        keyframes_dir / "kf_%04d.png",
        len(keyframes),
        out_dir / "keyframes_sheet.jpg",
        ffmpeg_bin,
        cols=4,
        thumb_width=400,
    )

    trans_sheets = extract_transition_bursts(
        video_path,
        keyframes,
        out_dir / "transitions",
        ffmpeg_bin,
        args.burst_fps,
        args.burst_window,
    )

    payload = {
        "meta": meta,
        "workspace_dir": str(out_dir),
        "video_file": str(video_path),
        "overview_sheet": str(overview_sheet) if overview_sheet else None,
        "keyframes": keyframes,
        "transition_sheets": trans_sheets,
    }
    meta_file = out_dir / "metadata.json"
    meta_file.write_text(json.dumps(payload, indent=2, ensure_ascii=False), encoding="utf-8")

    print(json.dumps({"status": "ok", "metadata_file": str(meta_file), "keyframes": len(keyframes)}, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
