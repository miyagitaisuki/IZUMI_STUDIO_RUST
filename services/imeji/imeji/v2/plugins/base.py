"""Core plugin contracts for IMEJI v2 ImageProvider and AudioProvider."""

from __future__ import annotations

from abc import ABC, abstractmethod
from dataclasses import dataclass, field
from typing import Any, Literal


@dataclass(frozen=True)
class ProviderCapabilities:
    name: str
    media_kind: Literal["image", "audio"]
    runtime: Literal["vulkan_subprocess", "pytorch_subprocess", "cpu_inprocess", "mock"]
    supported_tasks: tuple[str, ...]
    vram_estimate_mb: int
    ram_estimate_mb: int
    uses_gpu: bool = True


@dataclass
class ImageRequest:
    prompt: str
    negative_prompt: str = ""
    width: int = 512
    height: int = 512
    model: str = "sd15_fp16"
    steps: int = 16
    cfg_scale: float = 7.0
    seed: int = -1
    loras: list[dict[str, Any]] = field(default_factory=list)
    extra: dict[str, Any] = field(default_factory=dict)


@dataclass
class ImageResult:
    image_bytes: bytes
    width: int
    height: int
    seed_used: int
    provider_meta: dict[str, Any] = field(default_factory=dict)


@dataclass
class AudioRequest:
    prompt: str
    negative_prompt: str = ""
    task: Literal["sfx", "music"] = "sfx"
    duration_sec: float = 3.0
    steps: int = 28
    guidance_scale: float = 3.0
    seed: int = -1
    extra: dict[str, Any] = field(default_factory=dict)


@dataclass
class AudioResult:
    wav_bytes: bytes
    sample_rate: int
    channels: int
    duration_ms: int
    seed_used: int
    provider_meta: dict[str, Any] = field(default_factory=dict)


class BaseProvider(ABC):
    @property
    @abstractmethod
    def capabilities(self) -> ProviderCapabilities: ...

    @property
    @abstractmethod
    def is_loaded(self) -> bool: ...

    @abstractmethod
    def load(self) -> None:
        """Start subprocess / load weights into memory."""

    @abstractmethod
    def unload(self) -> None:
        """Terminate subprocess / release weights -> 0 MB VRAM residual."""


class ImageProvider(BaseProvider):
    @abstractmethod
    def generate(self, req: ImageRequest) -> ImageResult: ...


class AudioProvider(BaseProvider):
    @abstractmethod
    def generate(self, req: AudioRequest) -> AudioResult: ...
