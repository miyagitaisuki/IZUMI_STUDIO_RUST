"""Audio DSP utilities: silence trimming, equal-power seamless loop, -14 LUFS normalization, OGG/WAV encode, waveform PNG."""

from __future__ import annotations

import io
import shutil
import subprocess
import tempfile
import wave
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw


def wav_bytes_to_float32(wav_bytes: bytes) -> tuple[np.ndarray, int, int]:
    """Decode PCM-16 WAV bytes into float32 numpy array in [-1.0, 1.0]."""
    with wave.open(io.BytesIO(wav_bytes), "rb") as wf:
        sr = wf.getframerate()
        channels = wf.getnchannels()
        sampwidth = wf.getsampwidth()
        frames = wf.readframes(wf.getnframes())
    if sampwidth != 2:
        raise ValueError(f"Unsupported WAV sample width: {sampwidth} bytes (expected 16-bit PCM)")
    arr = np.frombuffer(frames, dtype="<i2").astype(np.float32) / 32768.0
    if channels > 1:
        arr = arr.reshape(-1, channels)
    return arr, sr, channels


def float32_to_wav_bytes(samples: np.ndarray, sample_rate: int) -> bytes:
    clipped = np.clip(samples, -1.0, 1.0)
    pcm16 = (clipped * 32767.0).astype("<i2")
    channels = 1 if clipped.ndim == 1 else int(clipped.shape[1])
    buf = io.BytesIO()
    with wave.open(buf, "wb") as wf:
        wf.setnchannels(channels)
        wf.setsampwidth(2)
        wf.setframerate(sample_rate)
        wf.writeframes(pcm16.tobytes())
    return buf.getvalue()


def trim_silence(samples: np.ndarray, sample_rate: int, *, threshold_db: float = -45.0, pad_ms: int = 15) -> np.ndarray:
    """Trim leading and trailing silence below threshold_db while keeping pad_ms guard."""
    if samples.shape[0] == 0:
        return samples
    amp = np.abs(samples) if samples.ndim == 1 else np.max(np.abs(samples), axis=1)
    thresh = 10.0 ** (threshold_db / 20.0)
    nz = np.where(amp >= thresh)[0]
    if nz.size == 0:
        return samples
    pad = int(sample_rate * pad_ms / 1000)
    start = max(0, int(nz[0]) - pad)
    end = min(samples.shape[0], int(nz[-1]) + 1 + pad)
    return samples[start:end].copy()


def apply_edge_fades(samples: np.ndarray, sample_rate: int, *, fade_ms: int = 10) -> np.ndarray:
    """Apply short linear fade-in/out to prevent DC offset clicks."""
    n = samples.shape[0]
    fade_n = min(int(sample_rate * fade_ms / 1000), n // 4)
    if fade_n <= 1:
        return samples
    out = samples.copy()
    ramp = np.linspace(0.0, 1.0, fade_n, dtype=np.float32)
    if out.ndim == 2:
        ramp = ramp[:, None]
    out[:fade_n] *= ramp
    out[-fade_n:] *= ramp[::-1]
    return out


def make_seamless_loop(samples: np.ndarray, sample_rate: int, crossfade_ms: int = 1500) -> np.ndarray:
    """Create a click-free loop using equal-power sin/cos crossfade over trailing crossfade_ms."""
    fade_n = int(sample_rate * crossfade_ms / 1000)
    if fade_n <= 0 or samples.shape[0] <= fade_n * 2:
        return samples

    body = samples[:-fade_n].copy()
    tail = samples[-fade_n:]

    # Equal-power curve: sin^2(t) + cos^2(t) == 1.0 -> constant perceived loudness across loop seam
    t = np.linspace(0.0, np.pi / 2.0, fade_n, dtype=np.float32)
    fade_in = np.sin(t)
    fade_out = np.cos(t)
    if samples.ndim == 2:
        fade_in = fade_in[:, None]
        fade_out = fade_out[:, None]

    body[:fade_n] = body[:fade_n] * fade_in + tail * fade_out
    return np.clip(body, -1.0, 1.0)


def normalize_loudness_lufs(
    samples: np.ndarray,
    sample_rate: int,
    *,
    target_lufs: float = -14.0,
    true_peak_db: float = -1.0,
) -> tuple[np.ndarray, str]:
    """
    Normalize audio to target LUFS (ITU-R BS.1770) with -1.0 dBFS peak ceiling.
    Priority: 1) pyloudnorm -> 2) ffmpeg loudnorm filter -> 3) NumPy RMS fallback.
    """
    if samples.shape[0] == 0 or float(np.max(np.abs(samples))) < 1e-6:
        return samples, "noop_silent"

    peak_limit = 10.0 ** (true_peak_db / 20.0)

    # 1) pyloudnorm (ITU-R BS.1770-4, requires >= 0.4s audio)
    if samples.shape[0] >= int(sample_rate * 0.45):
        try:
            import pyloudnorm as pyln  # type: ignore

            meter = pyln.Meter(sample_rate)
            loudness = float(meter.integrated_loudness(samples.astype(np.float64)))
            if np.isfinite(loudness) and loudness > -70.0:
                normed = pyln.normalize.loudness(samples.astype(np.float64), loudness, target_lufs).astype(np.float32)
                peak = float(np.max(np.abs(normed)))
                if peak > peak_limit:
                    normed *= peak_limit / peak
                return np.clip(normed, -1.0, 1.0), "pyloudnorm_bs1770"
        except Exception:
            pass

    # 2) ffmpeg loudnorm filter (ITU-R BS.1770, single-pass)
    ffmpeg_bin = shutil.which("ffmpeg")
    if ffmpeg_bin and samples.shape[0] >= int(sample_rate * 0.5):
        try:
            with tempfile.TemporaryDirectory(prefix="imeji_lufs_", ignore_cleanup_errors=True) as tmp:
                in_wav = Path(tmp) / "in.wav"
                out_wav = Path(tmp) / "out.wav"
                in_wav.write_bytes(float32_to_wav_bytes(samples, sample_rate))
                af = f"loudnorm=I={target_lufs:.1f}:TP={true_peak_db:.1f}:LRA=11"
                proc = subprocess.run(
                    [
                        ffmpeg_bin, "-y", "-hide_banner", "-loglevel", "error",
                        "-i", str(in_wav), "-af", af, "-ar", str(sample_rate), str(out_wav),
                    ],
                    capture_output=True,
                    timeout=30,
                    check=False,
                )
                if proc.returncode == 0 and out_wav.is_file():
                    normed, _, _ = wav_bytes_to_float32(out_wav.read_bytes())
                    return normed, "ffmpeg_loudnorm"
        except Exception:
            pass

    # 3) Lightweight NumPy RMS fallback with bounded gain (<= +12 dB) + true-peak limiter
    rms = float(np.sqrt(np.mean(samples.astype(np.float64) ** 2)))
    if rms > 1e-6:
        target_rms = 10.0 ** (target_lufs / 20.0)
        gain = min(target_rms / rms, 4.0)
        out = samples * np.float32(gain)
    else:
        out = samples.copy()
    peak = float(np.max(np.abs(out)))
    if peak > peak_limit:
        out = out * np.float32(peak_limit / peak)
    return np.clip(out, -1.0, 1.0), "numpy_rms_limiter"


def encode_audio_bytes(samples: np.ndarray, sample_rate: int, fmt: str = "ogg") -> tuple[bytes, str, str]:
    """Encode float32 audio to OGG Vorbis or PCM-16 WAV. Returns (bytes, actual_fmt, mime_type)."""
    target = fmt.lower()
    if target == "ogg":
        ffmpeg_bin = shutil.which("ffmpeg")
        if ffmpeg_bin:
            with tempfile.TemporaryDirectory(prefix="imeji_ogg_", ignore_cleanup_errors=True) as tmp:
                in_wav = Path(tmp) / "in.wav"
                out_ogg = Path(tmp) / "out.ogg"
                in_wav.write_bytes(float32_to_wav_bytes(samples, sample_rate))
                proc = subprocess.run(
                    [
                        ffmpeg_bin, "-y", "-hide_banner", "-loglevel", "error",
                        "-i", str(in_wav), "-c:a", "libvorbis", "-q:a", "5", str(out_ogg),
                    ],
                    capture_output=True,
                    timeout=30,
                    check=False,
                )
                if proc.returncode == 0 and out_ogg.is_file():
                    return out_ogg.read_bytes(), "ogg", "audio/ogg"
        try:
            import soundfile as sf

            buf = io.BytesIO()
            sf.write(buf, samples, sample_rate, format="OGG", subtype="VORBIS")
            return buf.getvalue(), "ogg", "audio/ogg"
        except Exception:
            pass

    return float32_to_wav_bytes(samples, sample_rate), "wav", "audio/wav"


def render_waveform_png(samples: np.ndarray, *, width: int = 256, height: int = 64) -> bytes:
    """Render a compact 256x64 PNG waveform preview for assets/thumbnails/."""
    mono = samples if samples.ndim == 1 else np.mean(samples, axis=1)
    img = Image.new("RGB", (width, height), (18, 22, 32))
    draw = ImageDraw.Draw(img)
    mid = height // 2
    draw.line((0, mid, width, mid), fill=(48, 58, 82), width=1)

    n = mono.shape[0]
    if n > 0:
        step = max(1, n // width)
        for x in range(width):
            start = min(x * step, n - 1)
            end = min(n, start + step)
            peak = float(np.max(np.abs(mono[start:end])))
            bar_h = max(1, int(round(peak * (mid - 4))))
            draw.line((x, mid - bar_h, x, mid + bar_h), fill=(76, 194, 255), width=1)

    buf = io.BytesIO()
    img.save(buf, format="PNG", optimize=True)
    return buf.getvalue()
