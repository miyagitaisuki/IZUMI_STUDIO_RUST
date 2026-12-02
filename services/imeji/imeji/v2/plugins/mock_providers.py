"""Deterministic Mock providers for fast Windows/CI end-to-end testing without weights."""

from __future__ import annotations

import hashlib
import io
import secrets

import numpy as np
from PIL import Image, ImageDraw

from .audio_dsp_provider import _samples_to_wav_bytes
from .base import (
    AudioProvider,
    AudioRequest,
    AudioResult,
    ImageProvider,
    ImageRequest,
    ImageResult,
    ProviderCapabilities,
)


class MockImageProvider(ImageProvider):
    """Deterministic procedural sprite/icon renderer for tests and dry-run demos."""

    def __init__(self, *, uses_gpu: bool = True, vram_estimate_mb: int = 2000, name: str = "mock_image") -> None:
        self._uses_gpu = uses_gpu
        self._vram_mb = vram_estimate_mb
        self._name = name
        self._loaded = False
        self.load_count = 0
        self.unload_count = 0
        self.generate_count = 0

    @property
    def capabilities(self) -> ProviderCapabilities:
        return ProviderCapabilities(
            name=self._name,
            media_kind="image",
            runtime="mock",
            supported_tasks=("icon", "sprite", "pixel_art", "ui_illustration", "concept"),
            vram_estimate_mb=self._vram_mb,
            ram_estimate_mb=128,
            uses_gpu=self._uses_gpu,
        )

    @property
    def is_loaded(self) -> bool:
        return self._loaded

    def load(self) -> None:
        self._loaded = True
        self.load_count += 1

    def unload(self) -> None:
        self._loaded = False
        self.unload_count += 1

    def generate(self, req: ImageRequest) -> ImageResult:
        if not self._loaded:
            self.load()
        self.generate_count += 1
        seed = req.seed if req.seed >= 0 else secrets.randbelow(2**31 - 1)
        digest = hashlib.sha256(f"{req.prompt}|{seed}".encode("utf-8")).digest()

        chroma = "chroma green" in req.prompt.lower() or "#00ff00" in req.prompt.lower()
        bg = (0, 255, 0) if chroma else (24 + (digest[0] % 40), 28 + (digest[1] % 40), 42 + (digest[2] % 40))
        fg1 = (120 + (digest[3] % 130), 80 + (digest[4] % 150), 90 + (digest[5] % 150))
        fg2 = (200, 210, 230)

        img = Image.new("RGB", (req.width, req.height), bg)
        draw = ImageDraw.Draw(img)
        cx, cy = req.width // 2, req.height // 2
        r = min(req.width, req.height) // 3
        draw.ellipse((cx - r, cy - r, cx + r, cy + r), fill=fg1, outline=(25, 25, 35), width=max(2, r // 12))
        draw.rectangle((cx - r // 3, cy - r // 2, cx + r // 3, cy + r // 2), fill=fg2, outline=(25, 25, 35), width=2)

        buf = io.BytesIO()
        img.save(buf, format="PNG")
        return ImageResult(
            image_bytes=buf.getvalue(),
            width=req.width,
            height=req.height,
            seed_used=seed,
            provider_meta={"backend": "mock_image", "model": req.model},
        )


class MockAudioProvider(AudioProvider):
    """Deterministic multi-harmonic audio generator for SFX & 10-20s music loop testing."""

    SAMPLE_RATE = 32000

    def __init__(self, *, uses_gpu: bool = True, vram_estimate_mb: int = 3000, name: str = "mock_audio") -> None:
        self._uses_gpu = uses_gpu
        self._vram_mb = vram_estimate_mb
        self._name = name
        self._loaded = False
        self.load_count = 0
        self.unload_count = 0
        self.generate_count = 0

    @property
    def capabilities(self) -> ProviderCapabilities:
        return ProviderCapabilities(
            name=self._name,
            media_kind="audio",
            runtime="mock",
            supported_tasks=("sfx", "music"),
            vram_estimate_mb=self._vram_mb,
            ram_estimate_mb=256,
            uses_gpu=self._uses_gpu,
        )

    @property
    def is_loaded(self) -> bool:
        return self._loaded

    def load(self) -> None:
        self._loaded = True
        self.load_count += 1

    def unload(self) -> None:
        self._loaded = False
        self.unload_count += 1

    def generate(self, req: AudioRequest) -> AudioResult:
        if not self._loaded:
            self.load()
        self.generate_count += 1
        seed = req.seed if req.seed >= 0 else secrets.randbelow(2**31 - 1)
        sr = self.SAMPLE_RATE
        n = max(1600, int(round(sr * float(req.duration_sec))))
        t = np.linspace(0.0, float(req.duration_sec), n, endpoint=False, dtype=np.float32)

        base_freq = 220.0 + float(seed % 220)
        if req.task == "music":
            sig = (
                0.35 * np.sin(2.0 * np.pi * base_freq * t)
                + 0.22 * np.sin(2.0 * np.pi * (base_freq * 1.25) * t)
                + 0.18 * np.sin(2.0 * np.pi * (base_freq * 1.5) * t)
            )
        else:
            env = np.exp(-3.0 * t / max(float(req.duration_sec), 0.1))
            sig = 0.65 * np.sin(2.0 * np.pi * (base_freq * 2.0) * t) * env

        wav_bytes = _samples_to_wav_bytes(sig.astype(np.float32), sr)
        return AudioResult(
            wav_bytes=wav_bytes,
            sample_rate=sr,
            channels=1,
            duration_ms=int(round(n * 1000.0 / sr)),
            seed_used=seed,
            provider_meta={"backend": "mock_audio", "task": req.task},
        )
