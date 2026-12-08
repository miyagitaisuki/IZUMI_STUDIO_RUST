"""Thin faster-whisper ML sidecar: transcribe audio to JSON word timestamps.

No CER scoring, matching, or orchestration lives here; Rust (`izumi-media`) owns QC.
Exit codes:
  0  - success, JSON list on stdout: [{"text": str, "start": float, "end": float}]
  2  - invalid arguments or audio file not found
  42 - faster-whisper (or PyAV/numpy) is not installed in this Python environment
"""

from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path

DEFAULT_WHISPER_MODEL = os.environ.get("OPENCUT_WHISPER_MODEL", "large-v3-turbo")
DEFAULT_WHISPER_COMPUTE = os.environ.get("OPENCUT_WHISPER_COMPUTE", "int8")
DEFAULT_WHISPER_DEVICE = os.environ.get("OPENCUT_WHISPER_DEVICE", "cpu")
DEFAULT_LANGUAGE = "ja"


def _configure_utf8_stdio() -> None:
    """Force UTF-8 on piped stdio (Windows defaults piped stdout to cp1252)."""
    for stream in (sys.stdout, sys.stderr):
        reconfigure = getattr(stream, "reconfigure", None)
        if callable(reconfigure):
            reconfigure(encoding="utf-8", errors="replace")


def _decode_audio(path: Path, sr: int = 16000):
    """Decode audio via PyAV directly so PyAV >= 17 works with faster-whisper."""
    import av
    import numpy as np

    chunks = []
    with av.open(str(path), mode="r") as container:
        if not container.streams.audio:
            return np.zeros(0, dtype=np.float32)
        resampler = av.audio.resampler.AudioResampler(
            format="s16", layout="mono", rate=sr
        )
        for frame in container.decode(audio=0):
            for out in resampler.resample(frame):
                chunks.append(out.to_ndarray().reshape(-1))
        for out in resampler.resample(None):
            chunks.append(out.to_ndarray().reshape(-1))
    if not chunks:
        return np.zeros(0, dtype=np.float32)
    return np.concatenate(chunks).astype(np.float32) / 32768.0


def transcribe_file(
    audio_path: Path,
    *,
    model_name: str,
    compute_type: str,
    device: str,
    language: str,
) -> list[dict]:
    """Run faster-whisper and return word-level (or segment fallback) JSON records."""
    try:
        from faster_whisper import WhisperModel
    except ImportError as exc:
        sys.stderr.write(f"MISSING_FASTER_WHISPER: {exc}\n")
        raise SystemExit(42) from exc

    try:
        audio = _decode_audio(audio_path)
    except ImportError as exc:
        sys.stderr.write(f"MISSING_FASTER_WHISPER: {exc}\n")
        raise SystemExit(42) from exc

    if len(audio) == 0:
        return []

    model = WhisperModel(model_name, device=device, compute_type=compute_type)
    segments, _info = model.transcribe(
        audio,
        language=language,
        word_timestamps=True,
        vad_filter=True,
    )
    words: list[dict] = []
    for seg in segments:
        if seg.words:
            for word in seg.words:
                txt = (word.word or "").strip()
                if txt:
                    words.append(
                        {
                            "text": txt,
                            "start": round(float(word.start), 3),
                            "end": round(float(word.end), 3),
                        }
                    )
        else:
            txt = (seg.text or "").strip()
            if txt:
                words.append(
                    {
                        "text": txt,
                        "start": round(float(seg.start), 3),
                        "end": round(float(seg.end), 3),
                    }
                )
    return words


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Thin faster-whisper sidecar returning JSON word timestamps."
    )
    parser.add_argument("--audio", required=True, help="Path to audio/video file")
    parser.add_argument("--model", default=DEFAULT_WHISPER_MODEL)
    parser.add_argument("--compute-type", default=DEFAULT_WHISPER_COMPUTE)
    parser.add_argument("--device", default=DEFAULT_WHISPER_DEVICE)
    parser.add_argument("--language", default=DEFAULT_LANGUAGE)
    return parser


def main(argv: list[str] | None = None) -> int:
    _configure_utf8_stdio()
    args = build_parser().parse_args(argv)
    audio_path = Path(args.audio)
    if not audio_path.is_file():
        sys.stderr.write(f"AUDIO_NOT_FOUND: {audio_path}\n")
        return 2
    words = transcribe_file(
        audio_path,
        model_name=args.model,
        compute_type=args.compute_type,
        device=args.device,
        language=args.language,
    )
    sys.stdout.write(json.dumps(words, ensure_ascii=False) + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
