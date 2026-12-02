"""Pydantic v2 request and response schemas for IMEJI v2 REST endpoints.

Preset-inheritable fields default to None so style_preset values take precedence
when the client omits them; explicit user values always override presets.
"""

from __future__ import annotations

from typing import Literal

from pydantic import BaseModel, Field


class LoraSpec(BaseModel):
    name: str = Field(..., min_length=1, max_length=128)
    weight: float = Field(default=0.8, ge=-2.0, le=2.0)


class ImageGenerateRequest(BaseModel):
    prompt: str = Field(..., min_length=1, max_length=2000)
    negative_prompt: str = ""
    width: int | None = Field(default=None, ge=64, le=1024)
    height: int | None = Field(default=None, ge=64, le=1024)
    asset_kind: Literal["icon", "sprite", "pixel_art", "ui_illustration", "concept"] | None = None
    style_preset: str | None = None
    provider: str | None = None
    model: str | None = None
    loras: list[LoraSpec] = Field(default_factory=list)
    steps: int | None = Field(default=None, ge=1, le=60)
    cfg_scale: float | None = Field(default=None, ge=0.0, le=20.0)
    seed: int = -1
    transparent_bg: bool | None = None
    bg_mode: Literal["chroma_green", "rembg", "none"] | None = None
    palette_colors: int | None = Field(default=None, ge=2, le=256)
    downscale_method: Literal["nearest", "lanczos"] | None = None
    format: Literal["png", "webp"] | None = None
    tags: list[str] = Field(default_factory=list)
    use_cache: bool = True
    semantic_reuse: bool = False
    wait: bool = True
    wait_timeout_sec: float = Field(default=30.0, ge=1.0, le=300.0)


class ImageBatchDefaults(BaseModel):
    negative_prompt: str | None = None
    width: int | None = Field(default=None, ge=64, le=1024)
    height: int | None = Field(default=None, ge=64, le=1024)
    asset_kind: Literal["icon", "sprite", "pixel_art", "ui_illustration", "concept"] | None = None
    style_preset: str | None = None
    provider: str | None = None
    model: str | None = None
    loras: list[LoraSpec] | None = None
    steps: int | None = Field(default=None, ge=1, le=60)
    cfg_scale: float | None = Field(default=None, ge=0.0, le=20.0)
    seed: int | None = None
    transparent_bg: bool | None = None
    bg_mode: Literal["chroma_green", "rembg", "none"] | None = None
    palette_colors: int | None = Field(default=None, ge=2, le=256)
    downscale_method: Literal["nearest", "lanczos"] | None = None
    format: Literal["png", "webp"] | None = None
    tags: list[str] | None = None
    use_cache: bool | None = None
    semantic_reuse: bool | None = None


class ImageBatchItem(ImageBatchDefaults):
    key: str | None = None
    prompt: str = Field(..., min_length=1, max_length=2000)


class ImageBatchRequest(BaseModel):
    provider: str | None = None
    model: str | None = None
    defaults: ImageBatchDefaults = Field(default_factory=ImageBatchDefaults)
    items: list[ImageBatchItem] = Field(..., min_length=1, max_length=32)


class AudioSFXRequest(BaseModel):
    prompt: str = Field(..., min_length=1, max_length=1500)
    negative_prompt: str = ""
    category: Literal["ui", "game_fx", "ambient", "foley"] = "game_fx"
    style_preset: str | None = None
    duration_sec: float | None = Field(default=None, ge=0.1, le=90.0)
    provider: str | None = None
    steps: int | None = Field(default=None, ge=4, le=80)
    guidance_scale: float | None = Field(default=None, ge=0.5, le=15.0)
    seed: int = -1
    trim_silence: bool | None = None
    normalize_lufs: float | None = Field(default=None, ge=-30.0, le=-6.0)
    format: Literal["ogg", "wav"] | None = None
    tags: list[str] = Field(default_factory=list)
    use_cache: bool = True
    semantic_reuse: bool = False
    wait: bool = True
    wait_timeout_sec: float = Field(default=45.0, ge=1.0, le=300.0)


class AudioMusicRequest(BaseModel):
    prompt: str = Field(..., min_length=1, max_length=1500)
    negative_prompt: str = ""
    lyrics: str = "[Instrumental]"
    bpm: int | None = Field(default=None, ge=40, le=240)
    keyscale: str | None = Field(default=None, max_length=32)
    timesignature: str | None = Field(default=None, max_length=8)
    style_preset: str | None = None
    duration_sec: float | None = Field(default=None, ge=10.0, le=90.0)
    loopable: bool | None = None
    crossfade_ms: int | None = Field(default=None, ge=250, le=4000)
    provider: str | None = None
    guidance_scale: float | None = Field(default=None, ge=0.5, le=15.0)
    seed: int = -1
    normalize_lufs: float | None = Field(default=None, ge=-30.0, le=-6.0)
    format: Literal["ogg", "wav"] | None = None
    tags: list[str] = Field(default_factory=list)
    use_cache: bool = True
    semantic_reuse: bool = False
    wait: bool = False
    wait_timeout_sec: float = Field(default=120.0, ge=1.0, le=300.0)


class GCRequest(BaseModel):
    max_cache_mb: int | None = Field(default=None, ge=0)
    delete_orphans: bool = True
    dry_run: bool = False
