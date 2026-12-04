"""Isolated PyTorch Audio Worker subprocess (Windows DirectML + automatic CPU fallback, Linux ROCm/CUDA).

Protocol guarantees:
- Redirects Python sys.stdout -> sys.stderr immediately so library/HF/tqdm logs NEVER corrupt JSON-RPC.
- Writes JSON-RPC lines exclusively to duplicated original FD 1 (_rpc_out).
- Automatically falls back to CPU (i5-11400F, float32) if DirectML fails on load or inference.
- Writes PCM-16 WAV directly to a temp file right before returning (unlinks on failure -> 0 leaks).
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import tempfile
from pathlib import Path
from typing import IO, Any


def _pick_temp_dir() -> Path:
    shm = Path("/dev/shm")
    if os.name != "nt" and shm.is_dir() and os.access(shm, os.W_OK):
        return shm
    return Path(tempfile.gettempdir())


def _select_device(requested: str, dtype_pref: str) -> tuple[Any, str, bool]:
    """Return (torch_device, device_label, use_fp16)."""
    import torch

    req = requested.lower()
    want_fp16 = dtype_pref.lower() in ("auto", "float16")

    if req in ("auto", "cuda", "rocm"):
        if torch.cuda.is_available():
            return torch.device("cuda"), "cuda", want_fp16
        if req in ("cuda", "rocm"):
            raise RuntimeError("CUDA/ROCm GPU requested but torch.cuda.is_available() is False.")

    if req in ("auto", "directml") and os.name == "nt":
        try:
            import torch_directml  # type: ignore

            return torch_directml.device(), "directml", want_fp16
        except ImportError:
            if req == "directml":
                raise RuntimeError("torch-directml is not installed in the audio venv.")

    return torch.device("cpu"), "cpu", False


def _load_pipeline(
    task: str,
    model_id: str,
    device: Any,
    use_fp16: bool,
    *,
    low_cpu_mem_usage: bool = True,
) -> dict[str, Any]:
    import torch

    dtype = torch.float16 if use_fp16 else torch.float32
    if task == "music":
        from transformers import AutoProcessor, MusicgenForConditionalGeneration

        processor = AutoProcessor.from_pretrained(model_id)
        model = MusicgenForConditionalGeneration.from_pretrained(
            model_id,
            torch_dtype=dtype,
            low_cpu_mem_usage=low_cpu_mem_usage,
        )
        model = model.to(device)
        model.eval()
        return {"kind": "musicgen", "processor": processor, "model": model, "dtype": dtype}

    from diffusers import AudioLDM2Pipeline

    pipe = AudioLDM2Pipeline.from_pretrained(
        model_id,
        torch_dtype=dtype,
        low_cpu_mem_usage=low_cpu_mem_usage,
    )
    pipe = pipe.to(device)
    if hasattr(pipe, "enable_attention_slicing"):
        pipe.enable_attention_slicing("auto")
    if hasattr(pipe, "enable_vae_slicing"):
        pipe.enable_vae_slicing()
    return {"kind": "audioldm2", "pipe": pipe, "dtype": dtype}


def _run_inference(
    bundle: dict[str, Any],
    req: dict[str, Any],
    device: Any,
    *,
    musicgen_max_tokens: int,
    audioldm2_max_sec: float,
) -> tuple[Any, int]:
    import numpy as np
    import torch

    seed = int(req.get("seed", 0))
    torch.manual_seed(seed)

    if bundle["kind"] == "musicgen":
        duration_sec = float(req.get("duration_sec", 10.0))
        max_new_tokens = max(50, min(int(round(duration_sec * 50.0)), musicgen_max_tokens))
        processor = bundle["processor"]
        model = bundle["model"]
        inputs = processor(text=[str(req["prompt"])], padding=True, return_tensors="pt")
        inputs = {k: v.to(device) for k, v in inputs.items()}
        with torch.inference_mode():
            audio_values = model.generate(
                **inputs,
                max_new_tokens=max_new_tokens,
                guidance_scale=float(req.get("guidance_scale", 3.0)),
                do_sample=True,
            )
        arr = audio_values[0, 0].detach().cpu().float().numpy()
        sr = int(getattr(model.config.audio_encoder, "sampling_rate", 32000))
        del inputs, audio_values
    else:
        duration_sec = max(0.5, min(float(req.get("duration_sec", 3.0)), audioldm2_max_sec))
        pipe = bundle["pipe"]
        gen = torch.Generator(device="cpu").manual_seed(seed)
        with torch.inference_mode():
            result = pipe(
                prompt=str(req["prompt"]),
                negative_prompt=str(req.get("negative_prompt") or "") or None,
                num_inference_steps=int(req.get("steps", 28)),
                audio_length_in_s=duration_sec,
                guidance_scale=float(req.get("guidance_scale", 3.5)),
                generator=gen,
            )
        arr = np.asarray(result.audios[0], dtype=np.float32)
        sr = 16000
        del result

    return np.clip(arr, -1.0, 1.0), sr


def _write_temp_wav(arr: Any, sr: int) -> dict[str, Any]:
    import soundfile as sf

    tmp_dir = _pick_temp_dir()
    fd, wav_name = tempfile.mkstemp(dir=str(tmp_dir), prefix="imeji_aud_", suffix=".wav")
    os.close(fd)
    try:
        sf.write(wav_name, arr, sr, subtype="PCM_16")
    except Exception:
        Path(wav_name).unlink(missing_ok=True)
        raise

    channels = 1 if arr.ndim == 1 else int(arr.shape[1])
    duration_ms = int(round(arr.shape[0] * 1000.0 / sr))
    return {
        "wav_path": wav_name,
        "sample_rate": sr,
        "channels": channels,
        "duration_ms": duration_ms,
    }


def _send_rpc(rpc_out: IO[str], payload: dict[str, Any]) -> None:
    rpc_out.write(json.dumps(payload, ensure_ascii=False) + "\n")
    rpc_out.flush()


def main() -> int:
    # Isolate JSON-RPC channel on duplicated FD 1; send all library prints to stderr
    rpc_fd = os.dup(1)
    rpc_out = os.fdopen(rpc_fd, "w", encoding="utf-8", buffering=1)
    os.dup2(2, 1)
    sys.stdout = sys.stderr

    parser = argparse.ArgumentParser(description="IMEJI v2 isolated audio inference worker")
    parser.add_argument("--task", choices=("sfx", "music"), required=True)
    parser.add_argument("--model", required=True)
    parser.add_argument("--device", default="auto")
    parser.add_argument("--dtype", choices=("auto", "float16", "float32"), default="auto")
    parser.add_argument(
        "--low-cpu-mem-usage",
        action=argparse.BooleanOptionalAction,
        default=True,
    )
    parser.add_argument("--musicgen-max-tokens", type=int, default=1200)
    parser.add_argument("--audioldm2-max-sec", type=float, default=10.0)
    args = parser.parse_args()

    try:
        import torch

        device, label, use_fp16 = _select_device(args.device, args.dtype)
        try:
            bundle = _load_pipeline(
                args.task, args.model, device, use_fp16, low_cpu_mem_usage=args.low_cpu_mem_usage
            )
        except Exception as load_exc:
            if label == "directml" and args.device.lower() == "auto":
                sys.stderr.write(f"[audio_worker] DirectML load failed ({load_exc}); falling back to CPU float32.\n")
                device, label, use_fp16 = torch.device("cpu"), "cpu_fallback", False
                bundle = _load_pipeline(
                    args.task, args.model, device, False, low_cpu_mem_usage=args.low_cpu_mem_usage
                )
            else:
                raise
        _send_rpc(rpc_out, {"status": "ready", "device": label, "fp16": use_fp16})
    except Exception as exc:
        _send_rpc(rpc_out, {"status": "error", "error": str(exc)})
        return 1

    for raw_line in sys.stdin:
        line = raw_line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
            if req.get("cmd") == "shutdown":
                break
            try:
                arr, sr = _run_inference(
                    bundle,
                    req,
                    device,
                    musicgen_max_tokens=args.musicgen_max_tokens,
                    audioldm2_max_sec=args.audioldm2_max_sec,
                )
            except Exception as run_exc:
                if label == "directml" and args.device.lower() == "auto":
                    import gc
                    import torch

                    sys.stderr.write(
                        f"[audio_worker] DirectML inference failed ({run_exc}); switching pipeline to CPU float32.\n"
                    )
                    del bundle
                    gc.collect()
                    device, label, use_fp16 = torch.device("cpu"), "cpu_fallback", False
                    bundle = _load_pipeline(
                        args.task, args.model, device, False, low_cpu_mem_usage=args.low_cpu_mem_usage
                    )
                    arr, sr = _run_inference(
                        bundle,
                        req,
                        device,
                        musicgen_max_tokens=args.musicgen_max_tokens,
                        audioldm2_max_sec=args.audioldm2_max_sec,
                    )
                else:
                    raise
            resp = _write_temp_wav(arr, sr)
            resp["device"] = label
            _send_rpc(rpc_out, resp)
            if label != "cpu":
                import gc

                gc.collect()
        except Exception as exc:
            _send_rpc(rpc_out, {"error": str(exc)})
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
