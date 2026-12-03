#!/usr/bin/env python3
"""Capture deterministic golden metrics for a built lesson (Chặng 0 · Mục 0.4).

Zero external dependencies (Python 3.10+ standard library + ffprobe/ffmpeg).
Extracts:
  - Canonical SHA-256 hashes of visuals.json, project.json, markers.json
  - Video metadata (duration, fps, resolution, frame count, audio stream info)
  - Audio loudness (Integrated LUFS & True Peak dBTP via ffmpeg ebur128)
  - Sampled frame SHA-256 hashes at 10%, 50%, 90% of video duration
  - Normalized lesson_qc verdict (if qc report JSON is present)

Outputs a compact metrics.json suitable for Git (never commits .mp4/.wav).
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import math
import re
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Any

SCHEMA_VERSION = 1
DEFAULT_FLOAT_PRECISION = 6
SAMPLE_PERCENTS = (10, 50, 90)
SUBPROCESS_TIMEOUT_S = 180


class CaptureError(RuntimeError):
    """Raised when required inputs or media probes fail."""


def canonicalize_value(value: Any, precision: int = DEFAULT_FLOAT_PRECISION) -> Any:
    """Recursively normalize JSON values for deterministic cross-platform hashing."""
    if isinstance(value, bool) or value is None or isinstance(value, int):
        return value
    if isinstance(value, float):
        if math.isnan(value) or math.isinf(value):
            raise CaptureError(f"Non-finite float encountered in JSON: {value!r}")
        rounded = round(value, precision)
        if rounded == 0.0:
            rounded = 0.0  # eliminate -0.0
        return rounded
    if isinstance(value, str):
        return value.replace("\r\n", "\n").replace("\r", "\n")
    if isinstance(value, list):
        return [canonicalize_value(item, precision) for item in value]
    if isinstance(value, dict):
        return {
            str(k): canonicalize_value(v, precision)
            for k, v in sorted(value.items(), key=lambda kv: str(kv[0]))
        }
    return value


def canonical_json_bytes(data: Any, precision: int = DEFAULT_FLOAT_PRECISION) -> bytes:
    """Serialize normalized JSON deterministically as compact UTF-8 bytes."""
    normalized = canonicalize_value(data, precision=precision)
    text = json.dumps(
        normalized,
        sort_keys=True,
        ensure_ascii=False,
        separators=(",", ":"),
        allow_nan=False,
    )
    return text.encode("utf-8")


def hash_canonical_json_file(
    path: Path, precision: int = DEFAULT_FLOAT_PRECISION
) -> dict[str, Any]:
    """Read a JSON file, canonicalize it, and return SHA-256 + byte size."""
    try:
        raw_text = path.read_text(encoding="utf-8-sig")
    except OSError as exc:
        raise CaptureError(f"Cannot read JSON file '{path}': {exc}") from exc

    try:
        parsed = json.loads(raw_text)
    except json.JSONDecodeError as exc:
        raise CaptureError(f"Invalid JSON in '{path}': {exc}") from exc

    canonical_bytes = canonical_json_bytes(parsed, precision=precision)
    digest = hashlib.sha256(canonical_bytes).hexdigest()
    return {
        "file": path.name,
        "sha256": digest,
        "canonical_bytes": len(canonical_bytes),
    }


def _run_cmd(cmd: list[str], timeout_s: int = SUBPROCESS_TIMEOUT_S) -> subprocess.CompletedProcess[bytes]:
    """Run a subprocess safely without shell injection and with UTF-8/binary capture."""
    try:
        return subprocess.run(
            cmd,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            stdin=subprocess.DEVNULL,
            timeout=timeout_s,
            check=False,
        )
    except FileNotFoundError as exc:
        raise CaptureError(f"Executable not found: '{cmd[0]}'") from exc
    except subprocess.TimeoutExpired as exc:
        raise CaptureError(f"Command timed out after {timeout_s}s: {' '.join(cmd)}") from exc


def _parse_fraction(raw: str | None) -> float | None:
    """Parse ffprobe rational frame rate like '30/1' or '30000/1001'."""
    if not raw or raw in ("0/0", "N/A"):
        return None
    if "/" in raw:
        num_s, den_s = raw.split("/", 1)
        try:
            num = float(num_s)
            den = float(den_s)
        except ValueError:
            return None
        if den == 0.0:
            return None
        return round(num / den, 6)
    try:
        return round(float(raw), 6)
    except ValueError:
        return None


def probe_video(video_path: Path, ffprobe_bin: str = "ffprobe") -> dict[str, Any]:
    """Extract duration, resolution, fps, frame count, and audio presence via ffprobe."""
    cmd = [
        ffprobe_bin,
        "-v",
        "error",
        "-print_format",
        "json",
        "-show_format",
        "-show_streams",
        str(video_path),
    ]
    res = _run_cmd(cmd)
    if res.returncode != 0:
        err = res.stderr.decode("utf-8", errors="replace").strip()
        raise CaptureError(f"ffprobe failed for '{video_path}': {err}")

    try:
        payload = json.loads(res.stdout.decode("utf-8", errors="replace"))
    except json.JSONDecodeError as exc:
        raise CaptureError(f"Invalid ffprobe JSON for '{video_path}': {exc}") from exc

    streams = payload.get("streams") or []
    fmt = payload.get("format") or {}

    video_stream = next((s for s in streams if s.get("codec_type") == "video"), None)
    audio_stream = next((s for s in streams if s.get("codec_type") == "audio"), None)
    if video_stream is None:
        raise CaptureError(f"No video stream found in '{video_path}'")

    duration_raw = fmt.get("duration") or video_stream.get("duration")
    try:
        duration_sec = round(float(duration_raw), 6) if duration_raw is not None else 0.0
    except ValueError as exc:
        raise CaptureError(f"Invalid duration '{duration_raw}' in '{video_path}'") from exc

    fps = _parse_fraction(video_stream.get("avg_frame_rate")) or _parse_fraction(
        video_stream.get("r_frame_rate")
    )

    nb_frames_raw = video_stream.get("nb_frames")
    nb_frames: int | None = None
    if nb_frames_raw is not None and str(nb_frames_raw).isdigit():
        nb_frames = int(nb_frames_raw)
    elif fps is not None and duration_sec > 0.0:
        nb_frames = int(round(duration_sec * fps))

    audio_sample_rate: int | None = None
    if audio_stream is not None:
        sr = audio_stream.get("sample_rate")
        if sr is not None and str(sr).isdigit():
            audio_sample_rate = int(sr)

    return {
        "file": video_path.name,
        "duration_sec": duration_sec,
        "fps": fps,
        "nb_frames": nb_frames,
        "width": int(video_stream.get("width", 0)),
        "height": int(video_stream.get("height", 0)),
        "video_codec": video_stream.get("codec_name"),
        "has_audio": audio_stream is not None,
        "audio_codec": audio_stream.get("codec_name") if audio_stream else None,
        "audio_sample_rate": audio_sample_rate,
    }


_SUMMARY_RE = re.compile(r"Summary:\s*(.*)", re.DOTALL)
_I_LUFS_RE = re.compile(r"\bI:\s*(-?\d+(?:\.\d+)?)\s*LUFS")
_LRA_RE = re.compile(r"\bLRA:\s*(-?\d+(?:\.\d+)?)\s*LU")
_TRUE_PEAK_RE = re.compile(r"Peak:\s*(-?\d+(?:\.\d+)?)\s*dBFS")


def parse_ebur128_stderr(stderr_text: str) -> dict[str, float | None]:
    """Parse integrated LUFS, LRA, and True Peak from ffmpeg ebur128 stderr output."""
    summary_match = _SUMMARY_RE.search(stderr_text)
    search_zone = summary_match.group(1) if summary_match else stderr_text

    i_match = _I_LUFS_RE.search(search_zone)
    lra_match = _LRA_RE.search(search_zone)
    peak_match = _TRUE_PEAK_RE.search(search_zone)

    return {
        "integrated_lufs": round(float(i_match.group(1)), 3) if i_match else None,
        "lra_lu": round(float(lra_match.group(1)), 3) if lra_match else None,
        "true_peak_dbtp": round(float(peak_match.group(1)), 3) if peak_match else None,
    }


def measure_audio_loudness(video_path: Path, ffmpeg_bin: str = "ffmpeg") -> dict[str, float | None]:
    """Measure Integrated LUFS and True Peak dBTP using ffmpeg ebur128 filter."""
    cmd = [
        ffmpeg_bin,
        "-nostats",
        "-i",
        str(video_path),
        "-map",
        "0:a:0",
        "-af",
        "ebur128=peak=true",
        "-f",
        "null",
        "-",
    ]
    res = _run_cmd(cmd)
    stderr_text = res.stderr.decode("utf-8", errors="replace")
    if res.returncode != 0:
        raise CaptureError(f"ffmpeg ebur128 failed for '{video_path}': {stderr_text[-400:]}")
    return parse_ebur128_stderr(stderr_text)


def capture_frame_hashes(
    video_path: Path,
    duration_sec: float,
    percents: tuple[int, ...] = SAMPLE_PERCENTS,
    ffmpeg_bin: str = "ffmpeg",
) -> list[dict[str, Any]]:
    """Extract raw RGB24 single frames at given duration percentages and SHA-256 hash them."""
    if duration_sec <= 0.0:
        return []

    samples: list[dict[str, Any]] = []
    # Clamp timestamp slightly inside the video end so seek always yields a frame.
    max_ts = max(0.0, duration_sec - 0.05)

    for pct in percents:
        ts = min(max_ts, round(duration_sec * (pct / 100.0), 3))
        cmd = [
            ffmpeg_bin,
            "-v",
            "error",
            "-ss",
            f"{ts:.3f}",
            "-i",
            str(video_path),
            "-frames:v",
            "1",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "pipe:1",
        ]
        res = _run_cmd(cmd)
        if res.returncode != 0 or not res.stdout:
            err = res.stderr.decode("utf-8", errors="replace").strip()
            raise CaptureError(
                f"Failed to sample frame at {pct}% ({ts:.3f}s) from '{video_path}': {err}"
            )
        digest = hashlib.sha256(res.stdout).hexdigest()
        samples.append(
            {
                "percent": pct,
                "timestamp_sec": ts,
                "sha256_rgb24": digest,
                "bytes": len(res.stdout),
            }
        )
    return samples


def read_qc_summary(qc_path: Path) -> dict[str, Any]:
    """Read and normalize a lesson_qc JSON report."""
    try:
        data = json.loads(qc_path.read_text(encoding="utf-8-sig"))
    except (OSError, json.JSONDecodeError) as exc:
        raise CaptureError(f"Cannot parse QC report '{qc_path}': {exc}") from exc

    verdict: str | None = None
    for key in ("verdict", "status", "result", "overall"):
        val = data.get(key)
        if isinstance(val, str) and val.strip():
            verdict = val.strip().upper()
            break
    if verdict is None and isinstance(data.get("passed"), bool):
        verdict = "PASSED" if data["passed"] else "FAILED"

    errors = data.get("errors") or data.get("failures") or []
    warnings = data.get("warnings") or []
    return {
        "file": qc_path.name,
        "verdict": verdict or "UNKNOWN",
        "error_count": len(errors) if isinstance(errors, list) else 0,
        "warning_count": len(warnings) if isinstance(warnings, list) else 0,
        "sha256": hashlib.sha256(canonical_json_bytes(data)).hexdigest(),
    }


def _find_first(base_dir: Path, candidates: list[str]) -> Path | None:
    """Find the first existing file among relative path candidates."""
    for rel in candidates:
        p = base_dir / rel
        if p.is_file():
            return p
    return None


def discover_lesson_artifacts(lesson_dir: Path, lesson_id: str) -> dict[str, Path | None]:
    """Auto-discover standard IMEJI_STUDIO build artifacts inside a lesson folder."""
    visuals = _find_first(
        lesson_dir,
        [f"{lesson_id}.visuals.json", "visuals.json", f"outputs/{lesson_id}.visuals.json"],
    )
    project = _find_first(
        lesson_dir,
        ["project.json", f"{lesson_id}.project.json", "outputs/project.json"],
    )
    markers = _find_first(
        lesson_dir,
        ["markers.json", f"{lesson_id}.markers.json", "outputs/markers.json"],
    )
    video = _find_first(
        lesson_dir,
        [
            f"outputs/{lesson_id}.mp4",
            f"outputs/{lesson_id}_final.mp4",
            f"{lesson_id}.mp4",
            "outputs/final.mp4",
        ],
    )
    if video is None and (lesson_dir / "outputs").is_dir():
        mp4s = sorted(
            p
            for p in (lesson_dir / "outputs").glob("*.mp4")
            if "short" not in p.stem.lower() and "preview" not in p.stem.lower()
        )
        if mp4s:
            video = mp4s[0]

    qc_report = _find_first(
        lesson_dir,
        [
            "outputs/lesson_qc.json",
            "outputs/qc_report.json",
            "lesson_qc.json",
            "qc_report.json",
            f"outputs/{lesson_id}_qc.json",
        ],
    )
    return {
        "visuals": visuals,
        "project": project,
        "markers": markers,
        "video": video,
        "qc_report": qc_report,
    }


def capture_lesson_golden(
    lesson_dir: Path,
    *,
    lesson_id: str | None = None,
    video_path: Path | None = None,
    qc_path: Path | None = None,
    allow_partial: bool = False,
    ffmpeg_bin: str = "ffmpeg",
    ffprobe_bin: str = "ffprobe",
) -> dict[str, Any]:
    """Capture complete golden metrics dict for a built lesson."""
    if not lesson_dir.is_dir():
        raise CaptureError(f"Lesson directory does not exist: '{lesson_dir}'")

    resolved_id = lesson_id or lesson_dir.name
    discovered = discover_lesson_artifacts(lesson_dir, resolved_id)
    if video_path is not None:
        discovered["video"] = video_path
    if qc_path is not None:
        discovered["qc_report"] = qc_path

    missing: list[str] = []
    json_hashes: dict[str, Any] = {}
    for key in ("visuals", "project", "markers"):
        path = discovered[key]
        if path is None:
            missing.append(key)
            json_hashes[key] = None
        else:
            json_hashes[key] = hash_canonical_json_file(path)

    media_info: dict[str, Any] | None = None
    loudness: dict[str, float | None] | None = None
    frame_samples: list[dict[str, Any]] = []

    vid = discovered["video"]
    if vid is None:
        missing.append("video")
    else:
        media_info = probe_video(vid, ffprobe_bin=ffprobe_bin)
        if media_info["has_audio"]:
            loudness = measure_audio_loudness(vid, ffmpeg_bin=ffmpeg_bin)
        else:
            loudness = {"integrated_lufs": None, "lra_lu": None, "true_peak_dbtp": None}
        frame_samples = capture_frame_hashes(
            vid,
            duration_sec=media_info["duration_sec"],
            ffmpeg_bin=ffmpeg_bin,
        )

    qc_summary: dict[str, Any] | None = None
    if discovered["qc_report"] is not None:
        qc_summary = read_qc_summary(discovered["qc_report"])
    else:
        missing.append("qc_report")

    if not allow_partial and ("video" in missing or "visuals" in missing):
        raise CaptureError(
            f"Missing required artifacts for '{resolved_id}': {', '.join(missing)}. "
            "Pass --allow-partial to record partial metrics."
        )

    return {
        "schema_version": SCHEMA_VERSION,
        "lesson_id": resolved_id,
        "captured_at_utc": dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "json_hashes": json_hashes,
        "media": media_info,
        "loudness": loudness,
        "frame_samples": frame_samples,
        "lesson_qc": qc_summary,
        "missing_optional": missing,
    }


def build_arg_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Capture deterministic golden metrics (metrics.json) for a built lesson."
    )
    parser.add_argument("lesson_dir", type=Path, help="Path to the built lesson directory")
    parser.add_argument("--lesson-id", default=None, help="Override lesson ID (default: folder name)")
    parser.add_argument("--video", type=Path, default=None, help="Explicit path to final .mp4")
    parser.add_argument("--qc", type=Path, default=None, help="Explicit path to lesson_qc JSON")
    parser.add_argument(
        "--out",
        type=Path,
        default=None,
        help="Output metrics.json path (default: print to stdout)",
    )
    parser.add_argument(
        "--allow-partial",
        action="store_true",
        help="Allow missing video/visuals/qc files instead of exiting with error",
    )
    parser.add_argument("--ffmpeg", default=shutil.which("ffmpeg") or "ffmpeg")
    parser.add_argument("--ffprobe", default=shutil.which("ffprobe") or "ffprobe")
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_arg_parser()
    args = parser.parse_args(argv)
    try:
        metrics = capture_lesson_golden(
            args.lesson_dir,
            lesson_id=args.lesson_id,
            video_path=args.video,
            qc_path=args.qc,
            allow_partial=args.allow_partial,
            ffmpeg_bin=args.ffmpeg,
            ffprobe_bin=args.ffprobe,
        )
    except CaptureError as exc:
        print(f"[capture_lesson_golden] ERROR: {exc}", file=sys.stderr)
        return 1

    output_text = json.dumps(metrics, indent=2, ensure_ascii=False) + "\n"
    if args.out is not None:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(output_text, encoding="utf-8")
        print(f"Wrote golden metrics -> {args.out}")
    else:
        sys.stdout.write(output_text)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
