"""Pydantic v2 configuration loader for IMEJI v2 (YAML + environment overrides)."""

from __future__ import annotations

import os
from pathlib import Path
from typing import Any, Literal

import yaml
from pydantic import BaseModel, Field, field_validator


def _default_base_dir() -> Path:
    env_base = os.environ.get("IMEJI_V2_BASE_DIR") or os.environ.get("IMEJI_BASE_DIR")
    if env_base:
        return Path(env_base).resolve()
    return Path(__file__).resolve().parents[3]


class ServerConfig(BaseModel):
    host: str = "127.0.0.1"
    port: int = 8002
    uvicorn_workers: int = 1
    mount_in_v1: bool = False

    @field_validator("uvicorn_workers")
    @classmethod
    def _enforce_single_worker(cls, value: int) -> int:
        if value != 1:
            raise ValueError(
                "IMEJI v2 requires uvicorn_workers=1 because VRAMManager and JobScheduler "
                "use in-process GPU locks."
            )
        return value


class HardwareConfig(BaseModel):
    profile: str = "rtx5060ti_16gb_windows"
    vram_budget_mb: int = 14800
    ram_soft_limit_mb: int = 12000
    idle_unload_ttl_sec: int = 120
    audio_device: Literal["auto", "directml", "cuda", "rocm", "cpu"] = "auto"
    audio_dtype: Literal["auto", "float16", "float32"] = "auto"
    rocm_hsa_override_gfx: str = "10.3.0"
    miopen_cache_dir: str = "assets/cache/miopen"


class SchedulerConfig(BaseModel):
    max_queue_size: int = Field(default=50, ge=1, le=500)
    gpu_workers: int = Field(default=1, ge=1, le=1)
    cpu_postprocess_workers: int = Field(default=2, ge=1, le=8)
    transient_retries: int = Field(default=1, ge=0, le=3)


class StorageConfig(BaseModel):
    assets_root: str = "assets"
    db_path: str = "assets/metadata/imeji_v2.db"
    cache_max_mb: int = Field(default=2048, ge=0)
    cache_raw_intermediates: bool = False
    semantic_reuse_default: bool = False
    semantic_threshold: float = Field(default=0.90, ge=0.0, le=1.0)


class SDCppVulkanConfig(BaseModel):
    mode: Literal["server", "cli"] = "server"
    server_binary: str = "tools/sd_cpp/sd-server.exe"
    cli_binary: str = "tools/sd_cpp/sd-cli.exe"
    listen_port: int = 8188
    startup_timeout_sec: float = 60.0
    request_timeout_sec: float = 120.0
    models_dir: str = "models/image"
    loras_dir: str = "models/loras"
    models: dict[str, str] = Field(
        default_factory=lambda: {
            "sd15_fp16": "v1-5-pruned-emaonly-fp16.safetensors",
            "sdxl_turbo": "sdxl_turbo_q8_0.gguf",
            "flux_schnell_q4": "flux1-schnell-q4_k_s.gguf",
        }
    )
    model_vram_mb: dict[str, int] = Field(
        default_factory=lambda: {
            "sd15_fp16": 2600,
            "sdxl_turbo": 6400,
            "flux_schnell_q4": 7200,
        }
    )


class AceStepVulkanConfig(BaseModel):
    server_binary: str = "tools/acestep_cpp/ace-server.exe"
    models_dir: str = "models/acestep"
    adapters_dir: str = "models/acestep_adapters"
    device: str = "Vulkan0"
    listen_port: int = 8189
    keep_loaded: bool = False
    vae_chunk: int = 1024
    vae_overlap: int = 64
    lm_model: str = "acestep-5Hz-lm-1.7B-Q8_0.gguf"
    synth_model: str = "acestep-v15-turbo-Q8_0.gguf"
    use_cot_caption: bool = False
    inference_steps: int = 8
    guidance_scale: float = 1.0
    shift: float = 3.0
    vram_estimate_mb: int = 3600
    startup_timeout_sec: float = 60.0
    request_timeout_sec: float = 180.0


class AudioLocalConfig(BaseModel):
    python_exe: str = ".venv-audio/Scripts/python.exe"
    hf_cache_dir: str = "models/audio"
    musicgen_model: str = "facebook/musicgen-small"
    audioldm2_model: str = "cvssp/audioldm2"
    musicgen_max_tokens: int = Field(default=1200, ge=100, le=1500)
    audioldm2_max_sec: float = Field(default=10.0, ge=1.0, le=20.0)
    low_cpu_mem_usage: bool = True
    startup_timeout_sec: float = 120.0
    request_timeout_sec: float = 180.0


class ProvidersConfig(BaseModel):
    default_image: str = "sd_cpp_vulkan"
    default_sfx: str = "audioldm2_local"
    default_music: str = "acestep_vulkan"
    sd_cpp_vulkan: SDCppVulkanConfig = Field(default_factory=SDCppVulkanConfig)
    acestep_vulkan: AceStepVulkanConfig = Field(default_factory=AceStepVulkanConfig)
    audio_local: AudioLocalConfig = Field(default_factory=AudioLocalConfig)


class ImejiV2Settings(BaseModel):
    base_dir: Path = Field(default_factory=_default_base_dir)
    server: ServerConfig = Field(default_factory=ServerConfig)
    hardware: HardwareConfig = Field(default_factory=HardwareConfig)
    scheduler: SchedulerConfig = Field(default_factory=SchedulerConfig)
    storage: StorageConfig = Field(default_factory=StorageConfig)
    providers: ProvidersConfig = Field(default_factory=ProvidersConfig)

    def resolve_path(self, rel_or_abs: str | Path) -> Path:
        p = Path(rel_or_abs)
        return p if p.is_absolute() else (self.base_dir / p)

    @property
    def assets_dir(self) -> Path:
        return self.resolve_path(self.storage.assets_root)

    @property
    def db_file(self) -> Path:
        return self.resolve_path(self.storage.db_path)

    @property
    def presets_dir(self) -> Path:
        return self.base_dir / "config" / "presets"

    @property
    def plugins_dir(self) -> Path:
        return self.base_dir / "plugins"


def load_settings(
    config_path: str | Path | None = None,
    *,
    base_dir: Path | None = None,
) -> ImejiV2Settings:
    """Load IMEJI v2 settings from YAML with optional environment overrides."""
    resolved_base = (base_dir or _default_base_dir()).resolve()
    env_cfg = os.environ.get("IMEJI_CONFIG")
    cfg_file = Path(config_path or env_cfg or (resolved_base / "config" / "imeji.yaml"))
    if not cfg_file.is_absolute():
        cfg_file = resolved_base / cfg_file

    raw: dict[str, Any] = {}
    if cfg_file.is_file():
        loaded = yaml.safe_load(cfg_file.read_text(encoding="utf-8"))
        if isinstance(loaded, dict):
            raw = loaded

    raw["base_dir"] = resolved_base

    # Lightweight env overrides for CI / container / Windows scripts
    if os.environ.get("IMEJI_V2_PORT"):
        raw.setdefault("server", {})["port"] = int(os.environ["IMEJI_V2_PORT"])
    if os.environ.get("IMEJI_V2_DB_PATH"):
        raw.setdefault("storage", {})["db_path"] = os.environ["IMEJI_V2_DB_PATH"]
    if os.environ.get("IMEJI_V2_ASSETS_ROOT"):
        raw.setdefault("storage", {})["assets_root"] = os.environ["IMEJI_V2_ASSETS_ROOT"]
    if os.environ.get("IMEJI_V2_DEFAULT_IMAGE"):
        raw.setdefault("providers", {})["default_image"] = os.environ["IMEJI_V2_DEFAULT_IMAGE"]
    if os.environ.get("IMEJI_V2_DEFAULT_SFX"):
        raw.setdefault("providers", {})["default_sfx"] = os.environ["IMEJI_V2_DEFAULT_SFX"]
    if os.environ.get("IMEJI_V2_DEFAULT_MUSIC"):
        raw.setdefault("providers", {})["default_music"] = os.environ["IMEJI_V2_DEFAULT_MUSIC"]
    if os.environ.get("IMEJI_V2_IDLE_TTL_SEC"):
        raw.setdefault("hardware", {})["idle_unload_ttl_sec"] = int(os.environ["IMEJI_V2_IDLE_TTL_SEC"])

    return ImejiV2Settings.model_validate(raw)
