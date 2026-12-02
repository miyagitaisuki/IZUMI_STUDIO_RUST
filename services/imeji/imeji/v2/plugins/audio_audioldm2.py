"""AudioLDM2 provider for 1-5s SFX and ambient sound generation."""

from __future__ import annotations

from pathlib import Path

from .audio_musicgen import IsolatedAudioWorkerProxy
from .base import ProviderCapabilities


class AudioLDM2Provider(IsolatedAudioWorkerProxy):
    """AudioLDM2 provider running in isolated PyTorch subprocess (DirectML/ROCm/CPU)."""

    def __init__(self, *, python_exe: Path, model_id: str = "cvssp/audioldm2", **kwargs: object) -> None:
        cap = ProviderCapabilities(
            name="audioldm2_local",
            media_kind="audio",
            runtime="pytorch_subprocess",
            supported_tasks=("sfx",),
            vram_estimate_mb=5500,
            ram_estimate_mb=6000,
            uses_gpu=True,
        )
        worker_script = Path(__file__).resolve().with_name("audio_worker.py")
        super().__init__(
            python_exe=python_exe,
            worker_script=worker_script,
            task="sfx",
            model_id=model_id,
            cap=cap,
            **kwargs,  # type: ignore[arg-type]
        )
