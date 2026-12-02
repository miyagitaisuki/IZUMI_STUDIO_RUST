"""Audio compilation & post-processing pipeline for SFX and 10-20s seamless BGM loops."""

from __future__ import annotations

from typing import Any, Literal

from ..config.presets import PresetStore
from ..plugins.base import AudioRequest, AudioResult
from .audio_dsp import (
    apply_edge_fades,
    encode_audio_bytes,
    make_seamless_loop,
    normalize_loudness_lufs,
    render_waveform_png,
    trim_silence,
    wav_bytes_to_float32,
)


def _pick(val: Any, preset_val: Any, fallback: Any) -> Any:
    if val is not None:
        return val
    if preset_val is not None:
        return preset_val
    return fallback


def compile_audio_request(
    payload: dict[str, Any],
    *,
    task: Literal["sfx", "music"],
    presets: PresetStore,
) -> tuple[AudioRequest, dict[str, Any]]:
    """Compile SFX/Music payload + preset (preset wins over fallback when user omits field)."""
    preset_name = payload.get("style_preset")
    preset = presets.get_audio_preset(preset_name) if preset_name else {}

    parts = [
        str(preset.get("prompt_prefix") or "").strip(),
        str(payload["prompt"]).strip(),
    ]
    compiled_prompt = " ".join(p for p in parts if p)
    neg_parts = [
        str(preset.get("negative_prompt") or "").strip(),
        str(payload.get("negative_prompt") or "").strip(),
    ]
    compiled_neg = ", ".join(p for p in neg_parts if p)

    target_dur = float(
        _pick(payload.get("duration_sec"), preset.get("default_duration_sec"), 3.0 if task == "sfx" else 15.0)
    )
    loopable = bool(_pick(payload.get("loopable"), preset.get("loopable"), task == "music"))
    crossfade_ms = int(_pick(payload.get("crossfade_ms"), preset.get("crossfade_ms"), 1500))
    gen_dur = target_dur + (crossfade_ms / 1000.0) if (task == "music" and loopable) else target_dur

    steps = int(_pick(payload.get("steps"), preset.get("steps"), 28))
    guidance = float(_pick(payload.get("guidance_scale"), preset.get("guidance_scale"), 3.5 if task == "sfx" else 3.0))
    seed = int(_pick(payload.get("seed"), None, -1))
    trim_flag = bool(_pick(payload.get("trim_silence"), preset.get("trim_silence"), task == "sfx"))
    target_lufs = float(_pick(payload.get("normalize_lufs"), preset.get("normalize_lufs"), -14.0))
    fmt = str(_pick(payload.get("format"), preset.get("format"), "ogg")).lower()

    req = AudioRequest(
        prompt=compiled_prompt,
        negative_prompt=compiled_neg,
        task=task,
        duration_sec=gen_dur,
        steps=steps,
        guidance_scale=guidance,
        seed=seed,
        extra={
            "category": payload.get("category"),
            "lyrics": payload.get("lyrics") or "[Instrumental]",
            "bpm": payload.get("bpm"),
            "keyscale": payload.get("keyscale"),
            "timesignature": payload.get("timesignature"),
        },
    )
    post_plan = {
        "task": task,
        "target_duration_sec": target_dur,
        "loopable": loopable and task == "music",
        "crossfade_ms": crossfade_ms,
        "trim_silence": trim_flag,
        "normalize_lufs": target_lufs,
        "format": fmt,
    }
    return req, post_plan


def postprocess_audio(raw_result: AudioResult, post_plan: dict[str, Any]) -> dict[str, Any]:
    """Run CPU audio DSP: silence trim / equal-power loop crossfade / -14 LUFS norm / encode / waveform."""
    samples, sr, channels = wav_bytes_to_float32(raw_result.wav_bytes)

    if post_plan.get("loopable"):
        samples = make_seamless_loop(samples, sr, crossfade_ms=int(post_plan.get("crossfade_ms", 1500)))
    else:
        if post_plan.get("trim_silence"):
            samples = trim_silence(samples, sr)
        samples = apply_edge_fades(samples, sr, fade_ms=10)

    samples, norm_method = normalize_loudness_lufs(
        samples,
        sr,
        target_lufs=float(post_plan.get("normalize_lufs", -14.0)),
    )

    audio_bytes, actual_fmt, mime = encode_audio_bytes(samples, sr, fmt=str(post_plan.get("format", "ogg")))
    wave_png = render_waveform_png(samples)
    duration_ms = int(round(samples.shape[0] * 1000.0 / sr))

    return {
        "file_bytes": audio_bytes,
        "thumb_bytes": wave_png,
        "thumb_ext": "png",
        "format": actual_fmt,
        "mime_type": mime,
        "duration_ms": duration_ms,
        "sample_rate": sr,
        "channels": channels,
        "loopable": bool(post_plan.get("loopable", False)),
        "loudness_method": norm_method,
    }
