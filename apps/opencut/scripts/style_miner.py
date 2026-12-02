#!/usr/bin/env python3
"""Style Miner (`scripts/style_miner.py`) — Reference Video -> `style_recipes/<name>.yaml`.

Quantifies editing rhythm, audio SFX density, and visual composition from a reference
educational/motion-graphics video (`.mp4`) and emits a reusable `vislib` style recipe:

  1. Visual Shot & Pacing Analysis:
     - Primary: `PySceneDetect` (`open_video` + `SceneManager` + `AdaptiveDetector`)
     - Fallback: FFmpeg `select='gt(scene,0.3)'` cut detector
     - Computes ASL (Average Shot Length), hook ASL (0-6s) vs body ASL, `max_static_duration_sec`,
       and extracts up to 15 representative mid-shot keyframes for VLM / visual analysis.
  2. Audio Rhythm & SFX Density Analysis:
     - Extracts mono 22050 Hz WAV via FFmpeg
     - Primary: `librosa.feature.rms` + `librosa.onset.onset_detect(backtrack=True, energy=rms)`
     - Fallback: SciPy/NumPy spectral-flux onset peak detector + frame RMS
     - Computes `sfx_onsets_per_min`, `rms_mean`, `rms_dynamic_range_db`, and `sfx_density`.
  3. Visual Structure Analysis (Offline Heuristic + Optional Gemini VLM):
     - Measures aspect ratio (`16:9` / `9:16`), visual brightness/saturation, high-contrast
       text-band density across sampled keyframes; optionally queries Gemini multimodal API
       when `--vlm` and `GEMINI_API_KEY` are supplied.
  4. Maps measurements into `style_recipes/<name>.yaml` consumable by `vislib` & Visual Director.

Usage:
  python scripts/style_miner.py --source reference.mp4 --name fast_kenji_style
  python scripts/style_miner.py --source reference.mp4 --name fast_kenji_style --keyframes-dir out/kf
"""
from __future__ import annotations

import argparse
import base64
import json
import math
import os
from pathlib import Path
import re
import shutil
import statistics
import subprocess
import tempfile
import urllib.request
import wave
from typing import Any


def _np():
    import numpy as np  # noqa: PLC0415

    return np


def _yaml():
    import yaml  # noqa: PLC0415

    return yaml

REPO = Path(__file__).resolve().parent.parent
DEFAULT_RECIPES_DIR = REPO / "style_recipes"


def _ffmpeg() -> str:
    exe = os.environ.get("OPENCUT_FFMPEG") or shutil.which("ffmpeg")
    if not exe:
        raise RuntimeError("ffmpeg not found on PATH (or set OPENCUT_FFMPEG)")
    return exe


def _ffprobe() -> str:
    exe = os.environ.get("OPENCUT_FFPROBE") or shutil.which("ffprobe")
    if not exe:
        raise RuntimeError("ffprobe not found on PATH (or set OPENCUT_FFPROBE)")
    return exe


def probe_video(video_path: Path) -> dict[str, Any]:
    """Read width, height, fps, duration_sec, and has_audio via ffprobe."""
    cmd = [
        _ffprobe(),
        "-v",
        "error",
        "-show_streams",
        "-show_format",
        "-of",
        "json",
        str(video_path),
    ]
    done = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace", check=True)
    info = json.loads(done.stdout)
    streams = info.get("streams") or []
    v = next((s for s in streams if s.get("codec_type") == "video"), None)
    a = next((s for s in streams if s.get("codec_type") == "audio"), None)
    if v is None:
        raise RuntimeError(f"No video stream found in {video_path}")
    w = int(v.get("width", 1920))
    h = int(v.get("height", 1080))
    fps_raw = str(v.get("avg_frame_rate") or v.get("r_frame_rate") or "30/1")
    if "/" in fps_raw:
        num, den = fps_raw.split("/", 1)
        fps = float(num) / max(1.0, float(den))
    else:
        fps = float(fps_raw)
    dur = float((info.get("format") or {}).get("duration") or v.get("duration") or 0.0)
    aspect = "9:16" if h > w else "16:9"
    return {
        "width": w,
        "height": h,
        "fps": round(fps, 3),
        "duration_sec": round(dur, 3),
        "aspect_ratio": aspect,
        "has_audio": a is not None,
    }


# ---- 1. Shot Detection (PySceneDetect AdaptiveDetector + FFmpeg fallback) --


def detect_shots(
    video_path: Path,
    duration_sec: float,
    *,
    adaptive_threshold: float = 3.0,
    min_scene_len: int = 12,
) -> dict[str, Any]:
    """Detect visual shot boundaries `(start_s, end_s)` via PySceneDetect AdaptiveDetector,
    falling back to FFmpeg scene-score detection if PySceneDetect/OpenCV is unavailable."""
    shots: list[tuple[float, float]] = []
    engine = "pyscenedetect_adaptive"

    try:
        from scenedetect import AdaptiveDetector, SceneManager, open_video

        video = open_video(str(video_path))
        scene_manager = SceneManager()
        scene_manager.add_detector(
            AdaptiveDetector(adaptive_threshold=adaptive_threshold, min_scene_len=min_scene_len)
        )
        scene_manager.detect_scenes(video)
        scene_list = scene_manager.get_scene_list()
        for start, end in scene_list:
            s_sec = float(start.seconds if hasattr(start, "seconds") else start.get_seconds())
            e_sec = float(end.seconds if hasattr(end, "seconds") else end.get_seconds())
            if e_sec > s_sec + 0.05:
                shots.append((round(s_sec, 3), round(e_sec, 3)))
    except Exception:  # noqa: BLE001
        engine = "ffmpeg_scene"
        cmd = [
            _ffmpeg(),
            "-hide_banner",
            "-i",
            str(video_path),
            "-vf",
            "format=rgb24,select='gt(scene,0.08)',showinfo",
            "-f",
            "null",
            "-",
        ]
        done = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
        cuts = [0.0]
        for m in re.finditer(r"pts_time:([0-9]+(?:\.[0-9]+)?)", done.stderr):
            t = float(m.group(1))
            if t - cuts[-1] >= 0.4 and t < max(0.5, duration_sec - 0.15):
                cuts.append(round(t, 3))
        if duration_sec > cuts[-1] + 0.05:
            cuts.append(round(duration_sec, 3))
        for a, b in zip(cuts, cuts[1:]):
            shots.append((a, b))

    if not shots and duration_sec > 0:
        shots = [(0.0, round(duration_sec, 3))]

    lengths = [max(0.1, e - s) for s, e in shots]
    asl = round(sum(lengths) / len(lengths), 2)
    median_shot = round(statistics.median(lengths), 2)
    max_shot = round(max(lengths), 2)

    # Separate hook window (0..6s) vs body (> 6s)
    hook_shots = [max(0.1, min(e, 6.0) - s) for s, e in shots if s < 6.0]
    body_shots = [max(0.1, e - max(s, 6.0)) for s, e in shots if e > 6.0]
    hook_asl = round(sum(hook_shots) / len(hook_shots), 2) if hook_shots else asl
    body_asl = round(sum(body_shots) / len(body_shots), 2) if body_shots else asl

    if hook_asl <= 2.2:
        hook_energy = "high"
    elif hook_asl <= 4.0:
        hook_energy = "medium"
    else:
        hook_energy = "low"

    return {
        "engine": engine,
        "shot_count": len(shots),
        "shots": [{"start_s": s, "end_s": e, "duration_s": round(e - s, 3)} for s, e in shots],
        "asl_sec": asl,
        "median_shot_sec": median_shot,
        "max_static_duration_sec": round(min(max_shot, max(asl * 1.5, 2.5)), 2),
        "hook_asl_sec": hook_asl,
        "body_asl_sec": body_asl,
        "hook_energy": hook_energy,
    }


def extract_keyframes(
    video_path: Path,
    shots: list[dict[str, Any]],
    out_dir: Path,
    *,
    max_frames: int = 12,
) -> list[Path]:
    """Extract representative mid-shot PNG frames via FFmpeg (up to `max_frames`)."""
    out_dir.mkdir(parents=True, exist_ok=True)
    if not shots:
        return []
    # Evenly sample across detected shots so both hook and body are covered
    n = len(shots)
    if n <= max_frames:
        picked = shots
    else:
        indices = sorted({min(n - 1, int(round(i * (n - 1) / (max_frames - 1)))) for i in range(max_frames)})
        picked = [shots[i] for i in indices]

    exe = _ffmpeg()
    frames: list[Path] = []
    for idx, sh in enumerate(picked, start=1):
        mid = round((float(sh["start_s"]) + float(sh["end_s"])) / 2.0, 3)
        target = out_dir / f"kf_{idx:02d}_{mid:.2f}s.png"
        done = subprocess.run(
            [exe, "-y", "-loglevel", "error", "-ss", f"{mid:.3f}", "-i", str(video_path), "-frames:v", "1", str(target)],
            capture_output=True,
            text=True,
        )
        if done.returncode == 0 and target.exists():
            frames.append(target)
    return frames


# ---- 2. Audio Rhythm & SFX Onset Analysis (librosa + SciPy fallback) -------


def _extract_wav_mono(video_path: Path, wav_path: Path, sr: int = 22050) -> bool:
    done = subprocess.run(
        [_ffmpeg(), "-y", "-loglevel", "error", "-i", str(video_path), "-vn", "-ac", "1", "-ar", str(sr), "-f", "wav", str(wav_path)],
        capture_output=True,
        text=True,
    )
    return done.returncode == 0 and wav_path.exists() and wav_path.stat().st_size > 44


def _read_wav_float32(wav_path: Path) -> tuple[Any, int]:
    np = _np()
    with wave.open(str(wav_path), "rb") as wf:
        sr = wf.getframerate()
        n_frames = wf.getnframes()
        sw = wf.getsampwidth()
        raw = wf.readframes(n_frames)
    if sw == 2:
        y = np.frombuffer(raw, dtype=np.int16).astype(np.float32) / 32768.0
    elif sw == 4:
        y = np.frombuffer(raw, dtype=np.int32).astype(np.float32) / 2147483648.0
    else:
        y = (np.frombuffer(raw, dtype=np.uint8).astype(np.float32) - 128.0) / 128.0
    return y, sr


def analyze_audio_rhythm(video_path: Path, duration_sec: float) -> dict[str, Any]:
    """Analyze RMS energy and sudden SFX/transition onset peaks using `librosa`
    (with an equivalent SciPy STFT spectral-flux fallback when `librosa` is unavailable)."""
    with tempfile.TemporaryDirectory() as tmp:
        wav_path = Path(tmp) / "audio.wav"
        if not _extract_wav_mono(video_path, wav_path, sr=22050):
            return {
                "engine": "no_audio",
                "onset_count": 0,
                "sfx_peak_count": 0,
                "sfx_onsets_per_min": 0.0,
                "rms_mean": 0.0,
                "rms_dynamic_range_db": 0.0,
                "sfx_density": "low",
                "bgm_energy": "calm",
                "onset_times": [],
            }

        hop_length = 512
        onset_times: list[float] = []
        np = _np()
        rms_arr: Any
        sr: int
        engine = "librosa"

        try:
            import librosa

            y, sr = librosa.load(str(wav_path), sr=22050, mono=True)
            rms_arr = librosa.feature.rms(y=y, hop_length=hop_length)[0]
            onset_frames = librosa.onset.onset_detect(
                y=y,
                sr=sr,
                hop_length=hop_length,
                backtrack=True,
                energy=rms_arr,
            )
            onset_times = [round(float(t), 3) for t in librosa.frames_to_time(onset_frames, sr=sr, hop_length=hop_length)]
        except Exception:  # noqa: BLE001
            try:
                from scipy import signal

                engine = "scipy_spectral_flux"
                y, sr = _read_wav_float32(wav_path)
                if len(y) < hop_length:
                    rms_arr = np.array([float(np.sqrt(np.mean(y**2)) if len(y) else 0.0)], dtype=np.float32)
                else:
                    frame_len = 2048
                    n_frames = max(1, 1 + (len(y) - frame_len) // hop_length)
                    rms_vals = []
                    for i in range(n_frames):
                        seg = y[i * hop_length : i * hop_length + frame_len]
                        rms_vals.append(float(np.sqrt(np.mean(seg**2))) if len(seg) else 0.0)
                    rms_arr = np.array(rms_vals, dtype=np.float32)

                    _, times, zxx = signal.stft(y, fs=sr, nperseg=1024, noverlap=1024 - hop_length)
                    mag = np.abs(zxx)
                    flux = np.maximum(0.0, np.diff(mag, axis=1)).sum(axis=0)
                    if len(flux) > 2 and float(np.max(flux)) > 1e-5:
                        thresh = float(np.mean(flux) + 1.25 * np.std(flux))
                        min_dist = max(1, int(0.35 * sr / hop_length))
                        peaks, _ = signal.find_peaks(flux, height=thresh, distance=min_dist)
                        onset_times = [round(float(times[p + 1]), 3) for p in peaks if (p + 1) < len(times)]
            except Exception:  # noqa: BLE001
                engine = "numpy_rms_flux"
                y, sr = _read_wav_float32(wav_path)
                if len(y) < hop_length:
                    rms_arr = np.array([float(np.sqrt(np.mean(y**2)) if len(y) else 0.0)], dtype=np.float32)
                else:
                    frame_len = 2048
                    n_frames = max(1, 1 + (len(y) - frame_len) // hop_length)
                    rms_vals = []
                    for i in range(n_frames):
                        seg = y[i * hop_length : i * hop_length + frame_len]
                        rms_vals.append(float(np.sqrt(np.mean(seg**2))) if len(seg) else 0.0)
                    rms_arr = np.array(rms_vals, dtype=np.float32)
                    flux = np.maximum(0.0, np.diff(rms_arr))
                    if len(flux) > 2 and float(np.max(flux)) > 1e-5:
                        thresh = float(np.mean(flux) + 1.15 * np.std(flux))
                        min_dist = max(1, int(0.35 * sr / hop_length))
                        last_p = -min_dist
                        for p in range(1, len(flux) - 1):
                            if flux[p] >= thresh and flux[p] >= flux[p - 1] and flux[p] >= flux[p + 1] and (p - last_p) >= min_dist:
                                onset_times.append(round(float((p + 1) * hop_length / sr), 3))
                                last_p = p

        rms_mean = float(np.mean(rms_arr)) if len(rms_arr) else 0.0
        rms_std = float(np.std(rms_arr)) if len(rms_arr) else 0.0
        rms_p95 = float(np.percentile(rms_arr, 95)) if len(rms_arr) else 0.0
        rms_p10 = float(np.percentile(rms_arr, 10)) if len(rms_arr) else 0.0
        dyn_db = round(20.0 * math.log10(max(rms_p95, 1e-6) / max(rms_p10, 1e-5)), 2)

        # Count prominent SFX-like bursts (onsets coinciding with elevated RMS energy)
        sfx_peaks = 0
        peak_thresh = rms_mean + 0.8 * rms_std
        for t in onset_times:
            idx = min(len(rms_arr) - 1, max(0, int(round(t * sr / hop_length))))
            local_max = float(np.max(rms_arr[max(0, idx - 2) : min(len(rms_arr), idx + 3)]))
            if local_max >= peak_thresh:
                sfx_peaks += 1

        dur_min = max(duration_sec / 60.0, 1.0 / 60.0)
        onsets_per_min = round(len(onset_times) / dur_min, 2)
        sfx_per_min = round(sfx_peaks / dur_min, 2)

        if sfx_per_min >= 18.0 or onsets_per_min >= 30.0:
            sfx_density = "high"
        elif sfx_per_min >= 8.0 or onsets_per_min >= 14.0:
            sfx_density = "medium"
        else:
            sfx_density = "low"

        bgm_energy = "upbeat" if (rms_mean >= 0.08 or dyn_db >= 14.0) else ("moderate" if rms_mean >= 0.03 else "calm")

        return {
            "engine": engine,
            "onset_count": len(onset_times),
            "sfx_peak_count": sfx_peaks,
            "sfx_onsets_per_min": sfx_per_min,
            "all_onsets_per_min": onsets_per_min,
            "rms_mean": round(rms_mean, 4),
            "rms_dynamic_range_db": dyn_db,
            "sfx_density": sfx_density,
            "bgm_energy": bgm_energy,
            "onset_times": onset_times[:40],
        }


# ---- 3. Visual Composition Analysis (Offline Keyframe Metrics + Optional VLM)


def analyze_keyframes_visual(keyframes: list[Path], *, use_vlm: bool = False) -> dict[str, Any]:
    """Estimate visual density, brightness/saturation, and highlight style from sampled keyframes."""
    if not keyframes:
        return {
            "mode": "default_fallback",
            "text_density_limit": "medium",
            "highlight_mechanism": "line_cut",
            "avg_brightness": 0.5,
            "avg_edge_density": 0.1,
        }

    from PIL import Image

    np = _np()
    brightness_vals: list[float] = []
    edge_vals: list[float] = []
    for kf in keyframes:
        im = Image.open(kf).convert("RGB").resize((320, 180))
        arr = np.asarray(im, dtype=np.float32) / 255.0
        gray = 0.299 * arr[:, :, 0] + 0.587 * arr[:, :, 1] + 0.114 * arr[:, :, 2]
        brightness_vals.append(float(np.mean(gray)))
        gx = np.abs(np.diff(gray, axis=1))
        gy = np.abs(np.diff(gray, axis=0))
        edge_density = float(np.mean(gx > 0.12) + np.mean(gy > 0.12)) / 2.0
        edge_vals.append(edge_density)

    avg_bright = round(float(np.mean(brightness_vals)), 3)
    avg_edge = round(float(np.mean(edge_vals)), 3)
    text_density = "high" if avg_edge > 0.18 else ("medium" if avg_edge > 0.08 else "low")
    highlight_mech = "line_cut" if avg_edge <= 0.16 else "color_callout"

    result: dict[str, Any] = {
        "mode": "offline_heuristic",
        "keyframes_analyzed": len(keyframes),
        "avg_brightness": avg_bright,
        "avg_edge_density": avg_edge,
        "text_density_limit": text_density,
        "highlight_mechanism": highlight_mech,
    }

    api_key = os.environ.get("GEMINI_API_KEY")
    if use_vlm and api_key:
        try:
            vlm_res = _query_gemini_vlm(keyframes[:6], api_key)
            if vlm_res:
                result.update(vlm_res)
                result["mode"] = "gemini_vlm"
        except Exception as exc:  # noqa: BLE001
            result["vlm_error"] = str(exc)

    return result


def _query_gemini_vlm(keyframes: list[Path], api_key: str) -> dict[str, Any] | None:
    """Optional multimodal analysis via Gemini REST API when `--vlm` and `GEMINI_API_KEY` are provided."""
    parts: list[dict[str, Any]] = [
        {
            "text": (
                "Analyze these sampled frames from an educational video and return strict JSON with keys: "
                '"text_density_limit" ("low"|"medium"|"high"), '
                '"highlight_mechanism" ("line_cut"|"color_callout"|"zoom_box"), '
                '"character_presence" ("left"|"right"|"center"|"none").'
            )
        }
    ]
    for kf in keyframes:
        b64 = base64.b64encode(kf.read_bytes()).decode("ascii")
        parts.append({"inline_data": {"mime_type": "image/png", "data": b64}})

    url = f"https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent?key={api_key}"
    req = urllib.request.Request(
        url,
        data=json.dumps({"contents": [{"parts": parts}], "generationConfig": {"responseMimeType": "application/json"}}).encode("utf-8"),
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=45) as resp:
        payload = json.loads(resp.read().decode("utf-8"))
    txt = payload["candidates"][0]["content"]["parts"][0]["text"]
    parsed = json.loads(txt)
    return parsed if isinstance(parsed, dict) else None


# ---- 4. Recipe Synthesizer -------------------------------------------------


def mine_style(
    source_video: str | Path,
    name: str,
    *,
    out_dir: str | Path | None = None,
    keyframes_dir: str | Path | None = None,
    max_keyframes: int = 12,
    use_vlm: bool = False,
) -> tuple[dict[str, Any], Path]:
    """Run the complete 3-stage Style Miner and write `style_recipes/<name>.yaml`."""
    video_path = Path(source_video).resolve()
    if not video_path.exists():
        raise FileNotFoundError(f"Reference video not found: {video_path}")

    meta = probe_video(video_path)
    shots = detect_shots(video_path, meta["duration_sec"])
    audio = analyze_audio_rhythm(video_path, meta["duration_sec"])

    with tempfile.TemporaryDirectory() as tmp_kf:
        kf_dir = Path(keyframes_dir) if keyframes_dir else Path(tmp_kf)
        kf_paths = extract_keyframes(video_path, shots["shots"], kf_dir, max_frames=max_keyframes)
        visual = analyze_keyframes_visual(kf_paths, use_vlm=use_vlm)

    asl = shots["asl_sec"]
    if asl <= 3.5:
        preferred = ["title", "compare", "chalk", "cards"]
        outfit_interval = 4
    elif asl <= 6.0:
        preferred = ["grammar", "chalkboard", "kaiwa", "cards"]
        outfit_interval = 6
    else:
        preferred = ["doc", "email", "chalkboard", "drills"]
        outfit_interval = 8

    recipe: dict[str, Any] = {
        "recipe_id": name,
        "source_video": video_path.name,
        "measured_metrics": {
            "duration_sec": meta["duration_sec"],
            "aspect_ratio": meta["aspect_ratio"],
            "fps": meta["fps"],
            "shot_count": shots["shot_count"],
            "asl_sec": shots["asl_sec"],
            "hook_asl_sec": shots["hook_asl_sec"],
            "body_asl_sec": shots["body_asl_sec"],
            "shot_detector": shots["engine"],
            "sfx_onsets_per_min": audio["sfx_onsets_per_min"],
            "rms_mean": audio["rms_mean"],
            "rms_dynamic_range_db": audio["rms_dynamic_range_db"],
            "audio_analyzer": audio["engine"],
            "visual_analyzer": visual["mode"],
        },
        "pacing": {
            "avg_scene_duration_sec": shots["asl_sec"],
            "max_static_duration_sec": shots["max_static_duration_sec"],
            "hook_energy": shots["hook_energy"],
        },
        "visual_rules": {
            "preferred_components": preferred,
            "text_density_limit": visual["text_density_limit"],
            "highlight_mechanism": visual["highlight_mechanism"],
            "outfit_switch_interval": outfit_interval,
        },
        "audio_rhythm": {
            "sfx_density": audio["sfx_density"],
            "bgm_energy": audio["bgm_energy"],
        },
    }

    recipes_dir = Path(out_dir) if out_dir else DEFAULT_RECIPES_DIR
    recipes_dir.mkdir(parents=True, exist_ok=True)
    out_file = recipes_dir / f"{name}.yaml"
    out_file.write_text(_yaml().safe_dump(recipe, allow_unicode=True, sort_keys=False), encoding="utf-8")
    return recipe, out_file


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--source", required=True, help="Path to reference .mp4 video")
    parser.add_argument("--name", required=True, help="Style recipe name (saved as style_recipes/<name>.yaml)")
    parser.add_argument("--out-dir", default=str(DEFAULT_RECIPES_DIR), help="Output directory for YAML recipes")
    parser.add_argument("--keyframes-dir", default=None, help="Optional directory to persist sampled keyframes")
    parser.add_argument("--max-keyframes", type=int, default=12)
    parser.add_argument("--vlm", action="store_true", help="Enable optional Gemini VLM analysis (requires GEMINI_API_KEY)")
    args = parser.parse_args(argv)

    recipe, out_file = mine_style(
        args.source,
        args.name,
        out_dir=args.out_dir,
        keyframes_dir=args.keyframes_dir,
        max_keyframes=args.max_keyframes,
        use_vlm=args.vlm,
    )
    print(json.dumps({"recipe_file": str(out_file), "pacing": recipe["pacing"], "audio_rhythm": recipe["audio_rhythm"]}, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
