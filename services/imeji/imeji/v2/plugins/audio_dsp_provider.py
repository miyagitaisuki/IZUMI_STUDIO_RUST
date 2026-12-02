"""Zero-VRAM procedural DSP synthesizer for crisp UI clicks, retro SFX, and basic ambient."""

from __future__ import annotations

import io
import secrets
import wave

import numpy as np

from .base import AudioProvider, AudioRequest, AudioResult, ProviderCapabilities


def _samples_to_wav_bytes(samples: np.ndarray, sample_rate: int) -> bytes:
    clipped = np.clip(samples, -1.0, 1.0)
    pcm16 = (clipped * 32767.0).astype("<i2")
    buf = io.BytesIO()
    with wave.open(buf, "wb") as wf:
        wf.setnchannels(1)
        wf.setsampwidth(2)
        wf.setframerate(sample_rate)
        wf.writeframes(pcm16.tobytes())
    return buf.getvalue()


class DSPSynthProvider(AudioProvider):
    """0-VRAM CPU procedural synthesizer (<30ms) — bypasses GPU queue completely."""

    SAMPLE_RATE = 32000

    def __init__(self) -> None:
        self._loaded = True

    @property
    def capabilities(self) -> ProviderCapabilities:
        return ProviderCapabilities(
            name="dsp_synth",
            media_kind="audio",
            runtime="cpu_inprocess",
            supported_tasks=("sfx",),
            vram_estimate_mb=0,
            ram_estimate_mb=16,
            uses_gpu=False,
        )

    @property
    def is_loaded(self) -> bool:
        return self._loaded

    def load(self) -> None:
        self._loaded = True

    def unload(self) -> None:
        self._loaded = True

    def generate(self, req: AudioRequest) -> AudioResult:
        seed = req.seed if req.seed >= 0 else secrets.randbelow(2**31 - 1)
        rng = np.random.default_rng(seed)
        sr = self.SAMPLE_RATE
        dur = max(0.08, min(float(req.duration_sec), 5.0))
        n = int(round(sr * dur))
        t = np.linspace(0.0, dur, n, endpoint=False, dtype=np.float32)
        p = req.prompt.lower()

        if "laser" in p or "zap" in p:
            f0, f1 = 1400.0, 180.0
            freqs = f0 * ((f1 / f0) ** (t / max(dur, 1e-4)))
            phase = 2.0 * np.pi * np.cumsum(freqs) / sr
            env = np.exp(-5.0 * t / max(dur, 1e-4))
            sig = 0.75 * np.sin(phase) * env
        elif "explosion" in p or "boom" in p:
            noise = rng.uniform(-1.0, 1.0, size=n).astype(np.float32)
            # Simple low-pass moving average for heavy rumble
            kernel = np.ones(18, dtype=np.float32) / 18.0
            rumble = np.convolve(noise, kernel, mode="same")
            sub = np.sin(2.0 * np.pi * 55.0 * t)
            env = np.exp(-3.2 * t / max(dur, 1e-4))
            sig = (0.7 * rumble + 0.4 * sub) * env
        elif "rain" in p or "wind" in p or "ambient" in p:
            noise = rng.uniform(-1.0, 1.0, size=n).astype(np.float32)
            kernel = np.ones(12 if "rain" in p else 40, dtype=np.float32)
            kernel /= kernel.sum()
            sig = np.convolve(noise, kernel, mode="same") * 0.55
            mod = 0.75 + 0.25 * np.sin(2.0 * np.pi * 0.6 * t)
            sig = sig * mod
        elif "footstep" in p or "step" in p:
            noise = rng.uniform(-1.0, 1.0, size=n).astype(np.float32)
            env = np.exp(-22.0 * t)
            thud = np.sin(2.0 * np.pi * 110.0 * t) * np.exp(-18.0 * t)
            sig = (0.5 * noise * env + 0.6 * thud)
        elif "chime" in p or "coin" in p or "confirm" in p or "success" in p:
            half = n // 2
            sig = np.zeros(n, dtype=np.float32)
            sig[:half] = np.sin(2.0 * np.pi * 880.0 * t[:half]) * np.exp(-8.0 * t[:half])
            t2 = t[half:] - t[half]
            sig[half:] = np.sin(2.0 * np.pi * 1318.5 * t2) * np.exp(-6.0 * t2)
            sig *= 0.7
        else:
            # Default crisp UI button click
            click_dur = min(dur, 0.12)
            env = np.exp(-35.0 * t / max(click_dur, 1e-4))
            tone = np.sin(2.0 * np.pi * 1150.0 * t) + 0.4 * np.sin(2.0 * np.pi * 2300.0 * t)
            transient = rng.uniform(-0.3, 0.3, size=n).astype(np.float32) * np.exp(-120.0 * t)
            sig = (0.55 * tone * env + transient)

        wav_bytes = _samples_to_wav_bytes(sig.astype(np.float32), sr)
        return AudioResult(
            wav_bytes=wav_bytes,
            sample_rate=sr,
            channels=1,
            duration_ms=int(round(n * 1000.0 / sr)),
            seed_used=seed,
            provider_meta={"backend": "dsp_synth", "runtime": "cpu_inprocess"},
        )
